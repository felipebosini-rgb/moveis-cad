//! Os quadros da marcenaria (D8, M4a) de ponta a ponta no app, sem abrir janela: para todos os pontos
//! de partida, o número, o nome e as medidas finais de cada linha do quadro de peças são os da lista de
//! corte (`fabricacao::pecas_do_projeto`); o material, a fita por borda e o veio saem do projeto; as
//! ferragens do quadro somam as aplicadas do projeto, num móvel só e em dois móveis do mesmo ambiente.

use std::collections::{BTreeMap, BTreeSet};

use cad2d::vistas::{
    CodigoDeAviso, ParametrosVista, Vista, camadas, chapas_com_ficha, gerar_detalhe_de_marcenaria,
    paginas_do_quadro_de_ferragens, paginas_do_quadro_de_pecas,
};
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use fabricacao::{PecaFabricacao, Perfil};
use modelo::{
    Borda, Chapa, ConteudoDaMarcenaria, Face, Forma2D, Id, Material, Medida, Movel, Projeto,
    TipoMaterial, Usinagem, Veio, medida_exata,
};

use crate::movel_ui::testes::{catalogo, pedido_do_ponto};

/// Os textos da `AX-QUADRO` em linhas, de cima para baixo; dentro da linha, da esquerda para a direita.
/// A linha 0 é o título, a 1 o cabeçalho.
fn linhas(v: &Vista) -> Vec<Vec<String>> {
    let mut textos: Vec<(f64, f64, String)> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.posicao.y, t.posicao.x, t.valor.clone())),
            _ => None,
        })
        .collect();
    textos.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let mut saida: Vec<(f64, Vec<String>)> = Vec::new();
    for (y, _, valor) in textos {
        match saida.last_mut() {
            Some((ly, celulas)) if (*ly - y).abs() < 1e-9 => celulas.push(valor),
            _ => saida.push((y, vec![valor])),
        }
    }
    saida.into_iter().map(|(_, celulas)| celulas).collect()
}

/// Só as linhas de dados de cada folha (sem título e cabeçalho), em ordem.
fn dados_de_todas_as_folhas(
    p: &Projeto,
    m: Id<Movel>,
    conteudo: fn(u16) -> ConteudoDaMarcenaria,
    folhas: u16,
) -> Vec<Vec<String>> {
    (0..folhas)
        .flat_map(|pagina| {
            let v =
                gerar_detalhe_de_marcenaria(p, m, conteudo(pagina), &ParametrosVista::default());
            assert!(v.avisos.is_empty(), "{:?}", v.avisos);
            linhas(&v).into_iter().skip(2)
        })
        .collect()
}

fn quadro_de_pecas(p: &Projeto, m: Id<Movel>) -> Vec<Vec<String>> {
    dados_de_todas_as_folhas(
        p,
        m,
        |pagina| ConteudoDaMarcenaria::QuadroDePecas { pagina },
        paginas_do_quadro_de_pecas(p, m),
    )
}

fn quadro_de_ferragens(p: &Projeto, m: Id<Movel>) -> Vec<Vec<String>> {
    dados_de_todas_as_folhas(
        p,
        m,
        |pagina| ConteudoDaMarcenaria::QuadroDeFerragens { pagina },
        paginas_do_quadro_de_ferragens(p, m),
    )
}

/// Soma as quantidades do quadro de ferragens por nome (a coluna "Ferragem"; a quantidade é a última).
/// Linhas sem quantidade (a de "Sem ferragem aplicada.") ficam de fora.
fn quantidades_do_quadro(linhas: &[Vec<String>]) -> BTreeMap<String, u32> {
    let mut soma = BTreeMap::new();
    for l in linhas.iter().filter(|l| l.len() == 4) {
        let quantidade: u32 = l[3].parse().expect("quantidade do quadro");
        *soma.entry(l[1].clone()).or_insert(0) += quantidade;
    }
    soma
}

/// A coluna Fita do quadro, do jeito que ela deve sair: as bordas com fita agrupadas por material, na
/// ordem C1, C2, L1, L2 ("C1, L1: Fita branca"), e depois um "recorte: nome" por material de fita da
/// borda inclinada. As partes unidas por "; "; sem fita, "sem fita". Monta-se aqui, sem o código do
/// quadro.
fn fita_esperada(projeto: &Projeto, peca: &PecaFabricacao) -> String {
    let nome = |id: Id<Material>| {
        projeto
            .materiais()
            .obter(id)
            .expect("material da fita")
            .nome
            .clone()
    };
    let mut grupos: Vec<(Id<Material>, Vec<&str>)> = Vec::new();
    for (borda, fita) in peca.fitas.iter() {
        let rotulo = match borda {
            Borda::C1 => "C1",
            Borda::C2 => "C2",
            Borda::L1 => "L1",
            Borda::L2 => "L2",
        };
        match grupos.iter_mut().find(|(m, _)| *m == fita.material) {
            Some((_, bordas)) => bordas.push(rotulo),
            None => grupos.push((fita.material, vec![rotulo])),
        }
    }
    let mut partes: Vec<String> = grupos
        .iter()
        .map(|(m, bordas)| format!("{}: {}", bordas.join(", "), nome(*m)))
        .collect();
    let mut recortes: Vec<Id<Material>> = Vec::new();
    for borda in &peca.bordas_inclinadas {
        if !recortes.contains(&borda.material) {
            recortes.push(borda.material);
        }
    }
    partes.extend(recortes.iter().map(|m| format!("recorte: {}", nome(*m))));
    if partes.is_empty() {
        "sem fita".to_owned()
    } else {
        partes.join("; ")
    }
}

fn veio_por_extenso(veio: Veio) -> &'static str {
    match veio {
        Veio::Comprimento => "comprimento",
        Veio::Largura => "largura",
        Veio::Indiferente => "indiferente",
    }
}

#[test]
fn quadro_de_pecas_bate_com_a_lista_de_corte_em_todos_os_pontos_de_partida() {
    // Catálogo do teste: o MDF madeirado tem veio (sem ele, todas as peças saem "indiferente"), e a fita
    // preta entra para a frente, para que o quadro mostre mais de uma fita.
    let mut c = catalogo();
    if let Some(madeirado) = c.materiais.iter_mut().find(|m| m.codigo == "MDF-M18")
        && let TipoMaterial::Chapa { tem_veio, .. } = &mut madeirado.tipo
    {
        *tem_veio = true;
    }
    let mut preta = c
        .materiais
        .iter()
        .find(|m| m.codigo == "FITA-B")
        .cloned()
        .expect("fita do catálogo de teste");
    preta.codigo = "FITA-P".into();
    preta.nome = "Fita preta".into();
    c.materiais.push(preta);

    let perfil = fabricacao::perfis_de_fabrica().remove(0);
    let mut fitas_no_quadro: Vec<String> = Vec::new();
    let mut veios_no_quadro: Vec<String> = Vec::new();
    for partida in PontoDePartida::TODOS {
        let pedido = PedidoDeInsercao {
            fita_frente: Some("FITA-P".into()),
            ..pedido_do_ponto(partida)
        };
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        let pecas: Vec<_> = fabricacao::pecas_do_projeto(s.projeto(), &perfil)
            .into_iter()
            .filter(|p| p.movel == m)
            .collect();
        assert!(!pecas.is_empty(), "{partida:?}: sem peças");
        let quadro = quadro_de_pecas(s.projeto(), m);
        assert_eq!(quadro.len(), pecas.len(), "{partida:?}: número de linhas");
        for (linha, peca) in quadro.iter().zip(&pecas) {
            assert_eq!(linha[0], peca.numero, "{partida:?}: número");
            assert_eq!(linha[1], peca.nome, "{partida:?}: nome de {}", peca.numero);
            assert_eq!(
                linha[2],
                medida_exata(peca.comprimento_final),
                "{partida:?}: comprimento de {}",
                peca.numero
            );
            assert_eq!(
                linha[3],
                medida_exata(peca.largura_final),
                "{partida:?}: largura de {}",
                peca.numero
            );
            assert_eq!(
                linha[4],
                medida_exata(peca.espessura),
                "{partida:?}: espessura de {}",
                peca.numero
            );
            let material = s
                .projeto()
                .materiais()
                .obter(peca.material)
                .expect("material da peça")
                .nome
                .clone();
            assert_eq!(
                linha[5], material,
                "{partida:?}: material de {}",
                peca.numero
            );
            let fita = fita_esperada(s.projeto(), peca);
            assert_eq!(linha[6], fita, "{partida:?}: fita de {}", peca.numero);
            assert_eq!(
                linha[7],
                veio_por_extenso(peca.veio),
                "{partida:?}: veio de {}",
                peca.numero
            );
            fitas_no_quadro.push(linha[6].clone());
            veios_no_quadro.push(linha[7].clone());
        }
    }
    // Os pontos diagonais têm recorte com fita; a fita preta aparece na frente; ao menos um veio marca.
    assert!(
        fitas_no_quadro.iter().any(|f| f.contains("recorte: ")),
        "nenhuma peça com recorte"
    );
    assert!(
        fitas_no_quadro.iter().any(|f| f.contains("Fita preta")),
        "nenhuma peça com a fita preta"
    );
    assert!(
        veios_no_quadro.iter().any(|v| v != "indiferente"),
        "nenhum veio marcado"
    );
}

/// As quantidades aplicadas do projeto somadas por nome: dois itens de mesmo nome se somam, não se
/// sobrescrevem.
fn esperado_por_nome(projeto: &Projeto, perfil: &Perfil) -> BTreeMap<String, u32> {
    let mut soma = BTreeMap::new();
    for f in fabricacao::ferragens_do_projeto(projeto, perfil) {
        *soma.entry(f.nome).or_insert(0) += f.aplicadas;
    }
    soma
}

#[test]
fn quadro_de_ferragens_soma_as_aplicadas_do_projeto_num_movel_so() {
    let c = catalogo();
    let perfil = fabricacao::perfis_de_fabrica().remove(0);
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(partida), &c)
            .unwrap();
        let quadro = quadro_de_ferragens(s.projeto(), m);
        let esperado = esperado_por_nome(s.projeto(), &perfil);
        assert!(!esperado.is_empty(), "{partida:?}");
        assert_eq!(quantidades_do_quadro(&quadro), esperado, "{partida:?}");
    }
}

#[test]
fn quadro_de_ferragens_soma_dois_moveis_do_mesmo_ambiente() {
    let c = catalogo();
    let perfil = fabricacao::perfis_de_fabrica().remove(0);
    let mut s = Sessao::nova();
    let primeiro = s
        .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::Balcao), &c)
        .unwrap();
    let ambiente = s.projeto().obter(primeiro).unwrap().ambiente;
    let pedido = pedido_no_ambiente(PontoDePartida::Aereo, ambiente);
    let segundo = s.inserir_movel_de_partida(&pedido, &c).unwrap();
    let mut quadro = quadro_de_ferragens(s.projeto(), primeiro);
    quadro.extend(quadro_de_ferragens(s.projeto(), segundo));
    let esperado = esperado_por_nome(s.projeto(), &perfil);
    assert!(!esperado.is_empty());
    assert_eq!(quantidades_do_quadro(&quadro), esperado);
}

/// O pedido de um ponto de partida, no ambiente dado (o segundo móvel do mesmo ambiente).
fn pedido_no_ambiente(
    partida: PontoDePartida,
    ambiente: Id<modelo::Ambiente>,
) -> editor::PedidoDeInsercao {
    editor::PedidoDeInsercao {
        ambiente: Some(ambiente),
        ..pedido_do_ponto(partida)
    }
}

/// As coordenadas que a ficha de uma chapa tem de mostrar, como texto (`medida_exata`), pela regra do M7a
/// (`contrato-7a.md`, "Valores"): furo, o centro; rasgo paralelo a um eixo, as pontas no eixo dele e os dois
/// limites da largura no outro (`min − largura/2` e `min − largura/2 + largura`); rasgo inclinado, `de` e `ate`;
/// rebaixo e recorte, todos os vértices. Só as maiores que zero e menores que a medida da chapa no eixo. Sai das
/// usinagens da chapa (faces principal e verso, e o recorte, que é só da principal), sem o código da ficha.
fn coordenadas_esperadas(chapa: &Chapa) -> BTreeSet<String> {
    let mut xs: Vec<i32> = Vec::new();
    let mut ys: Vec<i32> = Vec::new();
    for u in &chapa.usinagens {
        if !matches!(u.face(), Some(Face::Principal) | Some(Face::Verso) | None) {
            continue;
        }
        match u {
            Usinagem::Furo { x, y, .. } => {
                xs.push(x.um());
                ys.push(y.um());
            }
            Usinagem::Rasgo {
                de, ate, largura, ..
            } => {
                let w = largura.um();
                let meio = w / 2;
                if de.y == ate.y {
                    xs.extend([de.x.um(), ate.x.um()]);
                    ys.extend([de.y.um() - meio, de.y.um() - meio + w]);
                } else if de.x == ate.x {
                    xs.extend([de.x.um() - meio, de.x.um() - meio + w]);
                    ys.extend([de.y.um(), ate.y.um()]);
                } else {
                    xs.extend([de.x.um(), ate.x.um()]);
                    ys.extend([de.y.um(), ate.y.um()]);
                }
            }
            Usinagem::Rebaixo { contorno, .. } | Usinagem::Recorte { contorno, .. } => {
                for p in contorno {
                    xs.push(p.x.um());
                    ys.push(p.y.um());
                }
            }
        }
    }
    let mut saida = BTreeSet::new();
    for (valores, tamanho) in [(&xs, chapa.comprimento.um()), (&ys, chapa.largura.um())] {
        for v in valores {
            if *v > 0 && *v < tamanho {
                saida.insert(medida_exata(Medida::de_um(*v)));
            }
        }
    }
    saida
}

/// D8, M7b: em todos os pontos de partida, a ficha de cada peça com usinagem mostra, nos textos de cota, todas as
/// coordenadas das usinagens das faces principal e verso. Nenhuma ficha dá peça não desenhada nem cota incompleta.
#[test]
fn ficha_de_peca_mostra_todas_as_coordenadas_das_usinagens_em_todos_os_pontos_de_partida() {
    let c = catalogo();
    let mut fichas = 0;
    let mut faltam: Vec<String> = Vec::new();
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s
            .inserir_movel_de_partida(&pedido_do_ponto(partida), &c)
            .unwrap();
        let projeto = s.projeto();
        for chapa_id in chapas_com_ficha(projeto, m) {
            fichas += 1;
            let chapa = projeto.obter(chapa_id).expect("chapa da ficha");
            let vista = gerar_detalhe_de_marcenaria(
                projeto,
                m,
                ConteudoDaMarcenaria::FichaDePeca { chapa: chapa_id },
                &ParametrosVista::default(),
            );
            assert!(
                vista
                    .avisos
                    .iter()
                    .all(|a| a.codigo != CodigoDeAviso::PecaNaoDesenhada
                        && a.codigo != CodigoDeAviso::CotasIncompletas),
                "{partida:?}, peça {}: {:?}",
                chapa.numero,
                vista.avisos
            );
            let textos: BTreeSet<String> = vista
                .documento
                .modelo
                .iter()
                .filter(|e| e.comuns.camada == camadas::COTA)
                .filter_map(|e| match &e.forma {
                    Forma2D::Texto(t) => Some(t.valor.clone()),
                    _ => None,
                })
                .collect();
            for coordenada in coordenadas_esperadas(chapa) {
                if !textos.contains(&coordenada) {
                    faltam.push(format!("{partida:?}, peça {}: {coordenada}", chapa.numero));
                }
            }
        }
    }
    assert!(fichas > 0, "nenhum ponto de partida tem chapa com ficha");
    assert!(faltam.is_empty(), "coordenadas sem cota: {faltam:?}");
}
