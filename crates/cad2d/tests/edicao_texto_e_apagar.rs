//! Texto da cota e apagar (etapa 3B): o porte de `TTesteEdicao` e `TTesteSelecao` que não dependem
//! da cota ligada. O desfazer pelo `modelo` está em `edicao_desfazer.rs`.
//!
//! O que depende da cota ligada (apagar a linha e a cota ligada a ela ser solta e avisada, o
//! DIMASSOC, a cota que acompanha a ponta da linha) foi para a etapa 3C: `cota_ligada_apagar.rs`,
//! `cota_ligada_mover.rs` e `cota_ligada_dimassoc.rs`.

mod comum;

use cad2d::cotas::nova_cota_linear;
use cad2d::documento::{Cota, Documento2D, Entidade2D, Forma2D, Id, TipoCota};
use cad2d::edicao::{
    Recusa, TipoAlca, alcas_da_selecao, apagar_entidades, cotas_ligadas_a, mover_alca,
    mudar_texto_cota, texto_no_lugar_padrao,
};
use cad2d::selecao::Selecao;
use comum::cotas::texto_do_bloco_da_cota;
use comum::doc;
use comum::edicao::*;

fn texto_do_primeiro_mtexto(d: &Documento2D, nome_bloco: &str) -> String {
    d.bloco(nome_bloco)
        .and_then(|b| {
            b.entidades.iter().find_map(|e| match &e.forma {
                Forma2D::TextoMultilinha(t) => Some(t.valor.clone()),
                _ => None,
            })
        })
        .unwrap_or_else(|| "(sem bloco)".to_owned())
}

fn selecao_de(ids: &[Id<Entidade2D>]) -> Selecao {
    let mut s = Selecao::nova();
    s.somar_varias(ids);
    s
}

// ---------------------------------------------------------------------------------------
// Texto da cota
// ---------------------------------------------------------------------------------------

/// Teste.edicao.pas: `MudarTextoDaCota`. `''` = a medida; `<>` = a medida no meio do texto; o
/// texto igual ao que está não muda nada.
// Pascal: TTesteEdicao.MudarTextoDaCota
#[test]
fn mudar_texto_da_cota() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let id = cota_n(&d, 1);
    let s = so(id);
    let g = ganchos();

    let r = mudar_texto_cota(&mut d, &s, "<> TIP", &g);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.ids_afetados, vec![id]);
    assert_eq!(r.cotas_a_redesenhar, vec![id]);
    assert_eq!(r.cotas_refeitas, 1);
    assert_eq!(cota_do(&d, id).texto, "<> TIP", "grupo 1");
    assert_eq!(
        texto_do_bloco_da_cota(&d, cota_do(&d, id)),
        "100.00 TIP",
        "medida no texto"
    );
    assert!(!cota_do(&d, id).desatualizada, "refeita");

    let r = mudar_texto_cota(&mut d, &s, "VER DETALHE", &g);
    assert!(r.mudou);
    assert_eq!(
        texto_do_bloco_da_cota(&d, cota_do(&d, id)),
        "VER DETALHE",
        "texto trocado"
    );

    let r = mudar_texto_cota(&mut d, &s, "", &g);
    assert!(r.mudou);
    assert_eq!(
        texto_do_bloco_da_cota(&d, cota_do(&d, id)),
        "100.00",
        "vazio = a medida"
    );

    let antes = d.clone();
    let r = mudar_texto_cota(&mut d, &s, "", &g);
    assert!(!r.mudou, "igual não muda");
    assert!(r.recusado_por(&Recusa::NadaMudou));
    assert_eq!(d, antes);
}

/// Teste.edicao.pas: `CotaDeRaioSoMudaOTexto` (a parte do texto). A cota de raio ou diâmetro não
/// é redesenhada: troca o grupo 1 e o texto do desenho atual.
// Pascal: TTesteEdicao.CotaDeRaioSoMudaOTexto (parte do texto)
#[test]
fn cota_de_raio_so_muda_o_texto() {
    let mut d = doc("autocad-2020-cad3-r2018.dxf");
    let id = d
        .modelo
        .iter()
        .find(|e| matches!(&e.forma, Forma2D::Cota(c) if matches!(c.tipo, TipoCota::Raio | TipoCota::Diametro)))
        .expect("o cad3 tem cota de raio ou diâmetro")
        .id;
    let nome_bloco = cota_do(&d, id).nome_bloco.clone();
    let antigo = texto_do_primeiro_mtexto(&d, &nome_bloco);
    let blocos = d.blocos.clone();
    let r = mudar_texto_cota(&mut d, &so(id), "<> TIP", &ganchos());
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(r.cotas_refeitas, 0, "não é redesenhada");
    assert!(r.cotas_a_redesenhar.is_empty());
    assert!(
        !cota_do(&d, id).desatualizada,
        "não fica marcada para redesenhar"
    );
    assert!(r.mensagem().contains("não redesenha"), "{}", r.mensagem());
    assert_eq!(
        texto_do_primeiro_mtexto(&d, &nome_bloco),
        format!("{antigo} TIP"),
        "medida mantida no texto"
    );
    assert_eq!(cota_do(&d, id).texto, "<> TIP");
    // Só o texto do bloco dela mudou.
    assert_eq!(d.blocos.len(), blocos.len());
    for (a, b) in blocos.iter().zip(&d.blocos) {
        if !a.nome.eq_ignore_ascii_case(&nome_bloco) {
            assert_eq!(a, b, "bloco {} intacto", a.nome);
        }
    }
    // Voltar a '' devolve a medida.
    let r = mudar_texto_cota(&mut d, &so(id), "", &ganchos());
    assert!(r.mudou);
    assert_eq!(texto_do_primeiro_mtexto(&d, &nome_bloco), antigo);
    assert_eq!(cota_do(&d, id).texto, "");
}

/// Teste.selecao.pas: `TextoSemRedesenhoEmBlocoDivididoERecusado`. Cota que o programa não
/// redesenha (raio) cujo desenho outra cota divide: trocar o texto mexeria nas duas, então recusa.
// Pascal: TTesteSelecao.TextoSemRedesenhoEmBlocoDivididoERecusado
#[test]
fn texto_sem_redesenho_em_bloco_dividido_e_recusado() {
    let mut d = Documento2D::novo();
    let c1 = nova_cota_linear(
        &mut d,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 20.0),
        0.0,
        "Standard",
    )
    .expect("cota nova")
    .id;
    let nome = cota_do(&d, c1).nome_bloco.clone();
    // O texto da cota 1 no desenho: 'A'.
    let g = ganchos();
    assert!(mudar_texto_cota(&mut d, &so(c1), "A", &g).mudou);
    let c2 = Entidade2D::nova(Forma2D::Cota(Cota {
        tipo: TipoCota::Raio,
        nome_bloco: nome.clone(),
        texto: "A".into(),
        ..Cota::default()
    }));
    let c2 = {
        let id = c2.id;
        d.modelo.push(c2);
        id
    };
    let antes = d.clone();
    let r = mudar_texto_cota(&mut d, &so(c2), "B", &g);
    assert!(!r.mudou, "recusa");
    assert!(
        r.recusado_por(&Recusa::BlocoDivididoSemRedesenho),
        "{:?}",
        r.recusa
    );
    assert!(
        r.mensagem().contains("divide o desenho"),
        "{}",
        r.mensagem()
    );
    assert_eq!(d, antes, "nada mudou");
    // Sem a outra, o bloco é só dela e o texto muda.
    let r = apagar_entidades(&mut d, &so(c1));
    assert!(r.mudou, "{}", r.mensagem());
    let r = mudar_texto_cota(&mut d, &so(c2), "B", &g);
    assert!(r.mudou, "sozinha muda: {}", r.mensagem());
    assert_eq!(texto_do_primeiro_mtexto(&d, &nome), "B");
}

/// Teste.selecao.pas: `TextoSoMudaComUmaCota`. Nenhuma ou mais de uma selecionada: recusa; uma
/// que não é cota: recusa.
// Pascal: TTesteSelecao.TextoSoMudaComUmaCota
#[test]
fn texto_so_muda_com_uma_cota() {
    let mut d = doc("autocad-2020-cad20-r2018.dxf");
    let cota = d
        .modelo
        .iter()
        .rev()
        .find(|e| matches!(e.forma, Forma2D::Cota(_)))
        .expect("cota")
        .id;
    let outra = d.modelo[0].id;
    assert_ne!(cota, outra);
    let antes = d.clone();
    let g = ganchos();
    let r = mudar_texto_cota(&mut d, &selecao_de(&[cota, outra]), "X", &g);
    assert!(!r.mudou);
    assert!(
        r.recusado_por(&Recusa::VariasSelecionadas { quantidade: 2 }),
        "{:?}",
        r.recusa
    );
    assert!(r.mensagem().contains("2 entidades"), "{}", r.mensagem());
    let r = mudar_texto_cota(&mut d, &Selecao::nova(), "X", &g);
    assert!(r.recusado_por(&Recusa::NadaSelecionado));
    let r = mudar_texto_cota(&mut d, &so(outra), "X", &g);
    assert!(!matches!(d.modelo[0].forma, Forma2D::Cota(_)));
    assert!(r.recusado_por(&Recusa::NaoECota), "{:?}", r.recusa);
    assert_eq!(d, antes, "nada mudou");
    let r = mudar_texto_cota(&mut d, &selecao_de(&[cota]), "X", &g);
    assert!(r.mudou, "{}", r.mensagem());
}

/// O texto no lugar padrão: tira o bit 128 e redesenha; já no lugar padrão, recusa.
#[test]
fn texto_no_lugar_padrao_tira_o_bit_128() {
    let mut d = doc("autocad-2020-cad15-antes-r2018.dxf");
    let id = cota_n(&d, 7);
    let g = ganchos();
    assert!(mover(&mut d, id, TipoAlca::Texto, 0, pt(1270.0, 60.0)).mudou);
    assert!(cota_do(&d, id).texto_movido);
    let linha_antes = cota_do(&d, id).ponto_definicao;
    let r = texto_no_lugar_padrao(&mut d, &so(id), &g);
    assert!(r.mudou, "{}", r.mensagem());
    assert!(!cota_do(&d, id).texto_movido);
    // A linha de cota fica onde está (cad15, cota 7).
    assert_eq!(cota_do(&d, id).ponto_definicao, linha_antes);
    let antes = d.clone();
    let r = texto_no_lugar_padrao(&mut d, &so(id), &g);
    assert!(r.recusado_por(&Recusa::TextoJaNoLugarPadrao));
    assert_eq!(d, antes);
}

// ---------------------------------------------------------------------------------------
// Apagar
// ---------------------------------------------------------------------------------------

/// Todas as ligações das cotas (e a anotação das chamadas) e os contornos das janelas apontam para
/// uma entidade da mesma lista: o que a validação do projeto exige.
fn referencias_fecham(d: &Documento2D) -> bool {
    let listas: Vec<&[Entidade2D]> = std::iter::once(d.modelo.as_slice())
        .chain(d.folhas.iter().map(|f| f.entidades.as_slice()))
        .collect();
    listas.iter().all(|l| {
        l.iter().all(|e| {
            let existe = |id: Id<Entidade2D>| l.iter().any(|x| x.id == id);
            match &e.forma {
                Forma2D::Cota(c) => c.ligacoes.iter().all(|x| x.entidade.is_none_or(existe)),
                Forma2D::Janela(j) => j.contorno.is_none_or(existe),
                Forma2D::Chamada(c) => c.anotacao.is_none_or(existe),
                _ => true,
            }
        })
    })
}

/// Teste.selecao.pas: `ApagarVariasEDesfazer` (a parte de apagar; o desfazer em
/// `edicao_desfazer.rs`). Apagar alternadas, em ordem de seleção contrária, e depois todas.
// Pascal: TTesteSelecao.ApagarVariasEDesfazer
#[test]
fn apagar_varias_tira_so_as_selecionadas_e_os_blocos_das_cotas() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let n = original.modelo.len();
    let nb = original.blocos.len();
    for volta in 0..2 {
        let mut d = original.clone();
        let mut s = Selecao::nova();
        let mut cotas = 0;
        for k in (0..n).rev() {
            if volta == 1 || k % 2 == 1 {
                s.somar(d.modelo[k].id);
                if matches!(d.modelo[k].forma, Forma2D::Cota(_)) {
                    cotas += 1;
                }
            }
        }
        assert!(cotas > 0, "há cotas no meio");
        let k = s.quantidade();
        let r = apagar_entidades(&mut d, &s);
        assert!(r.mudou, "{}", r.mensagem());
        assert_eq!(d.modelo.len(), n - k, "apagadas");
        assert_eq!(d.blocos.len(), nb - cotas, "blocos das cotas");
        assert_eq!(
            r.ids_afetados
                .iter()
                .filter(|i| s.esta_selecionada(**i))
                .count(),
            k
        );
        // As que ficam: as mesmas, na mesma ordem relativa.
        let ficam: Vec<_> = original
            .modelo
            .iter()
            .filter(|e| !s.esta_selecionada(e.id))
            .collect();
        assert_eq!(d.modelo.iter().collect::<Vec<_>>(), ficam);
        assert!(
            referencias_fecham(&d),
            "nenhuma ligação para entidade que saiu"
        );
        // `apagar_entidades` não mexe na seleção: quem chama a esvazia.
        assert_eq!(s.quantidade(), k);
    }
}

/// Teste.edicao.pas: `ApagarComDesfazer` (a parte do documento). A linha sai e a cota que era ligada
/// a ela fica (sem ligação para uma entidade que não existe); a cota apagada leva o bloco `*D`.
/// O aviso de quantas cotas perderam a ligação está em `cota_ligada_apagar.rs`.
// Pascal: TTesteEdicao.ApagarComDesfazer (parte do documento)
#[test]
fn apagar_linha_e_apagar_cota_do_cad16() {
    let mut d = doc("autocad-2020-cad16-antes-r2018.dxf");
    let n = d.modelo.len();
    let nb = d.blocos.len();
    let (l, c) = (linha_n(&d, 1), cota_n(&d, 1));
    let r = apagar_entidades(&mut d, &so(l));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.modelo.len(), n - 1, "uma a menos");
    assert!(d.modelo.iter().any(|e| e.id == c), "a cota fica");
    assert!(
        referencias_fecham(&d),
        "a cota não aponta para a linha que saiu"
    );
    assert!(
        !cota_do(&d, c)
            .ligacoes
            .iter()
            .any(|x| x.entidade == Some(l))
    );
    assert_eq!(d.blocos.len(), nb, "o bloco da cota fica");
    // A cota apagada leva o bloco.
    let r = apagar_entidades(&mut d, &so(c));
    assert!(r.mudou);
    assert_eq!(d.blocos.len(), nb - 1, "bloco sai junto");
    // Nada selecionado: recusa.
    let r = apagar_entidades(&mut d, &Selecao::nova());
    assert!(r.recusado_por(&Recusa::NadaSelecionado));
}

/// Teste.selecao.pas: `CotasQueDividemOBloco`. Duas cotas que dividem o mesmo `*D`: o bloco fica com
/// a que sobra e sai com a última; mudar o texto ou mover a alça de uma dá a ela um bloco próprio; e
/// mover cada alça de cada linha do cad16 (que leva as cotas ligadas, entre elas a c1 e a c2 que
/// dividem o bloco) nunca repete nome de bloco, deixa todas as cotas com desenho e o desfazer volta
/// igual.
// Pascal: TTesteSelecao.CotasQueDividemOBloco
#[test]
fn cotas_que_dividem_o_bloco() {
    let mut original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let lineares: Vec<_> = original
        .modelo
        .iter()
        .filter(|e| matches!(&e.forma, Forma2D::Cota(c) if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada)))
        .map(|e| e.id)
        .collect();
    let (c1, c2) = (lineares[0], lineares[1]);
    let bloco_de_c2 = cota_do(&original, c2).nome_bloco.clone();
    original
        .blocos
        .retain(|b| !b.nome.eq_ignore_ascii_case(&bloco_de_c2));
    let nome = cota_do(&original, c1).nome_bloco.clone();
    for e in &mut original.modelo {
        if e.id == c2
            && let Forma2D::Cota(c) = &mut e.forma
        {
            c.nome_bloco = nome.clone();
        }
    }
    let b = original.bloco(&nome).cloned().expect("bloco da c1");
    let g = ganchos();

    // Apagar uma: o bloco fica. Apagar a outra também: sai.
    let mut d = original.clone();
    assert!(apagar_entidades(&mut d, &so(c1)).mudou);
    assert_eq!(d.bloco(&nome), Some(&b), "bloco fica");
    assert!(apagar_entidades(&mut d, &so(c2)).mudou);
    assert!(d.bloco(&nome).is_none(), "bloco sai");

    // As duas juntas; e uma delas com outra entidade.
    let mut d = original.clone();
    assert!(apagar_entidades(&mut d, &selecao_de(&[c1, c2])).mudou);
    assert!(d.bloco(&nome).is_none(), "juntas: sai");
    let mut d = original.clone();
    let outra = d
        .modelo
        .iter()
        .find(|e| !matches!(e.forma, Forma2D::Cota(_)))
        .unwrap()
        .id;
    assert!(apagar_entidades(&mut d, &selecao_de(&[c1, outra])).mudou);
    assert_eq!(d.bloco(&nome), Some(&b), "com outra entidade: fica");

    // Mudar o texto: a mudada ganha bloco próprio, a outra fica com o bloco e o aviso diz.
    let mut d = original.clone();
    let r = mudar_texto_cota(&mut d, &so(c1), "SEPARADA", &g);
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(
        d.bloco(&cota_do(&d, c2).nome_bloco),
        Some(&b),
        "a outra fica com o bloco"
    );
    assert!(
        !cota_do(&d, c1).nome_bloco.eq_ignore_ascii_case(&nome),
        "bloco próprio"
    );
    assert!(
        d.bloco(&cota_do(&d, c1).nome_bloco).is_some(),
        "desenho próprio"
    );
    assert!(
        r.mensagem().contains("ganhou o bloco próprio"),
        "{}",
        r.mensagem()
    );

    // Mover a alça: o mesmo.
    let mut d = original.clone();
    let s = so(c1);
    let a0 = alcas_da_selecao(&d, &s)[0];
    let r = mover_alca(
        &mut d,
        &s,
        0,
        pt(a0.alca.ponto.x + 1.0, a0.alca.ponto.y + 1.0),
        &g,
    );
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(
        d.bloco(&cota_do(&d, c2).nome_bloco),
        Some(&b),
        "alça: a outra fica com o bloco"
    );
    assert!(!cota_do(&d, c1).nome_bloco.eq_ignore_ascii_case(&nome));

    // Entidades com cotas ligadas: nenhum nome de bloco repetido, e o desfazer volta igual.
    let mut cena = Cena::nova(original.clone());
    let linhas: Vec<_> = original
        .modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Linha(_)))
        .map(|e| e.id)
        .collect();
    let mut movidas = 0;
    for l in linhas {
        let s = so(l);
        for (j, a) in alcas_da_selecao(&original, &s).iter().enumerate() {
            let para = pt(a.alca.ponto.x + 1.0, a.alca.ponto.y + 1.0);
            let r = cena.editar("Mover alça", |d| mover_alca(d, &s, j, para, &g));
            if !r.mudou {
                continue;
            }
            movidas += 1;
            let depois = cena.doc();
            for b in &depois.blocos {
                let primeiro = depois
                    .blocos
                    .iter()
                    .find(|x| x.nome.eq_ignore_ascii_case(&b.nome));
                assert_eq!(primeiro, Some(b), "nome único {}", b.nome);
            }
            assert!(
                depois.bloco(&cota_do(depois, c1).nome_bloco).is_some(),
                "C1 tem desenho"
            );
            assert!(
                depois.bloco(&cota_do(depois, c2).nome_bloco).is_some(),
                "C2 tem desenho"
            );
            assert!(cena.desfazer());
            igual("depois da linha e da alça", cena.doc(), &original);
        }
    }
    assert!(movidas > 0, "alguma linha foi movida");
}

/// Teste.selecao.pas: `JanelasDaFolhaNaoSeApagam`.
// Pascal: TTesteSelecao.JanelasDaFolhaNaoSeApagam
#[test]
fn janelas_da_folha_nao_se_apagam() {
    let mut d = doc("autocad-2020-cad17-r2018.dxf");
    let janelas: Vec<_> = d.folhas[0]
        .entidades
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Janela(_)))
        .map(|e| e.id)
        .collect();
    assert!(janelas.len() > 1, "várias janelas");
    let antes = d.clone();
    let r = apagar_entidades(&mut d, &selecao_de(&janelas));
    assert!(!r.mudou);
    assert!(
        r.recusado_por(&Recusa::JanelasNaoSeApagam),
        "{:?}",
        r.recusa
    );
    assert!(r.mensagem().contains("janela da folha"), "{}", r.mensagem());
    assert_eq!(d, antes, "nada mudou");
}

/// Teste.selecao.pas: `ApagarContornoDaJanelaComOutras`. Apagar o contorno de uma janela recortada
/// junto com outra entidade e com a própria janela: a janela fica (e volta ao retângulo), as outras
/// saem, e o aviso diz da janela. O desfazer devolve o contorno e a ligação da janela a ele, e o DXF
/// de antes e o de depois do desfazer são iguais byte a byte.
// Pascal: TTesteSelecao.ApagarContornoDaJanelaComOutras
#[test]
fn apagar_contorno_da_janela_com_outras() {
    let original = doc("autocad-2020-cad17-r2018.dxf");
    let antes = comum::gravar(&original);
    let (janela, contorno) = original
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) => j.contorno.map(|c| (e.id, c)),
            _ => None,
        })
        .expect("há janela recortada");
    let outra = original.modelo[0].id;
    let mut c = Cena::nova(original.clone());
    let sel = selecao_de(&[contorno, outra, janela]);
    let r = c.editar("Apagar", |d| apagar_entidades(d, &sel));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(
        r.mensagem().contains("janela"),
        "avisa da janela: {}",
        r.mensagem()
    );
    let d = c.doc().clone();
    let j = d
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .find(|e| e.id == janela)
        .expect("a janela fica");
    assert!(
        matches!(&j.forma, Forma2D::Janela(j) if j.contorno.is_none()),
        "sem contorno"
    );
    assert!(
        !d.listas()
            .flatten()
            .any(|e| e.id == contorno || e.id == outra),
        "as outras saíram"
    );
    assert!(
        r.ids_afetados.contains(&janela),
        "a janela mudou (voltou ao retângulo)"
    );
    assert!(referencias_fecham(&d));
    // Desfazer: o contorno e o recorte voltam, e o arquivo é o de antes.
    assert!(c.desfazer());
    assert!(
        matches!(
            &c.doc().listas().flatten().find(|e| e.id == janela).unwrap().forma,
            Forma2D::Janela(j) if j.contorno == Some(contorno)
        ),
        "contorno de volta"
    );
    igual("apagar contorno e outras", c.doc(), &original);
    assert_eq!(comum::gravar(c.doc()), antes, "igual byte a byte");
}

/// Apagar o contorno sozinho (sem a janela selecionada) também solta o recorte.
#[test]
fn apagar_so_o_contorno_da_janela_volta_ao_retangulo() {
    let mut d = doc("autocad-2020-cad17-r2018.dxf");
    let (janela, contorno) = d
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .find_map(|e| match &e.forma {
            Forma2D::Janela(j) => j.contorno.map(|c| (e.id, c)),
            _ => None,
        })
        .unwrap();
    let r = apagar_entidades(&mut d, &so(contorno));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(matches!(
        &d.listas().flatten().find(|e| e.id == janela).unwrap().forma,
        Forma2D::Janela(j) if j.contorno.is_none()
    ));
    assert!(referencias_fecham(&d));
}

/// Teste.selecao.pas: `AlcasDeVariasELimite`. 101 linhas: com 100 selecionadas há 3 alças por linha,
/// achar a alça pelo ponto e mover só a dona; com 101, nenhuma alça e a recusa cita o limite.
// Pascal: TTesteSelecao.AlcasDeVariasELimite
#[test]
fn alcas_de_varias_e_limite() {
    use cad2d::documento::{Linha, Vetor3D};
    use cad2d::edicao::achar_alca;
    let mut d = Documento2D::novo();
    let mut ls = Vec::new();
    for k in 0..=100 {
        let x = f64::from(k) * 10.0;
        let e = Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x, 0.0, 0.0),
            fim: Vetor3D::novo(x, 5.0, 0.0),
        }));
        ls.push(e.id);
        d.modelo.push(e);
    }
    let mut s = Selecao::nova();
    s.somar_varias(&ls[..100]);
    let alcas = alcas_da_selecao(&d, &s);
    assert_eq!(alcas.len(), 300, "3 por linha");
    assert_eq!(alcas[3].entidade, ls[1], "a quarta é da segunda linha");
    let k = achar_alca(&alcas, pt(10.0, 0.0), 0.1).expect("alça perto de (10, 0)");
    let r = mover_alca(&mut d, &s, k, pt(10.0, -3.0), &ganchos());
    assert!(r.mudou, "move só a dona da alça: {}", r.mensagem());
    let y = |d: &Documento2D, i: usize| match &d.modelo[i].forma {
        Forma2D::Linha(l) => l.inicio.y,
        _ => unreachable!(),
    };
    assert!((y(&d, 1) + 3.0).abs() < 1e-9);
    assert!(y(&d, 0).abs() < 1e-9);
    assert_eq!(s.quantidade(), 100, "a seleção continua");
    s.somar(ls[100]);
    assert!(
        alcas_da_selecao(&d, &s).is_empty(),
        "acima do limite, nenhuma"
    );
    let r = mover_alca(&mut d, &s, 0, pt(0.0, 1.0), &ganchos());
    assert!(!r.mudou);
    assert!(r.mensagem().contains("GRIPOBJLIMIT"), "{}", r.mensagem());
}

/// Entrada hostil no apagar: `Id` que não existe, `Id` só de bloco, repetido na seleção.
#[test]
fn apagar_ids_que_nao_estao_no_modelo() {
    let mut d = doc("autocad-2020-cad16-antes-r2018.dxf");
    let antes = d.clone();
    let r = apagar_entidades(&mut d, &so(Id::novo()));
    assert!(!r.mudou);
    assert!(r.recusado_por(&Recusa::EntidadeForaDoDocumento));
    // Uma entidade que só existe dentro de um bloco `*D` não se apaga pela seleção.
    let de_bloco = d
        .blocos
        .iter()
        .find_map(|b| b.entidades.first())
        .map(|e| e.id)
        .expect("entidade de bloco");
    let r = apagar_entidades(&mut d, &so(de_bloco));
    assert!(!r.mudou);
    assert_eq!(d, antes);
    // A mesma duas vezes na seleção: apaga uma vez.
    let l = linha_n(&d, 1);
    let mut s = Selecao::nova();
    s.somar(l);
    s.somar(l);
    let r = apagar_entidades(&mut d, &s);
    assert!(r.mudou);
    assert_eq!(r.ids_afetados.iter().filter(|i| **i == l).count(), 1);
    assert_eq!(d.modelo.len(), antes.modelo.len() - 1);
    // A cota ligada à linha (a c1 do cad16) é achada na lista de antes.
    assert_eq!(
        cotas_ligadas_a(&antes.modelo, entidade(&antes, l), antes.tem_associacao),
        vec![cota_n(&antes, 1)]
    );
}

/// Apagar numa folha: a entidade da folha sai da lista da folha, e as do modelo não mexem.
#[test]
fn apagar_entidade_de_folha() {
    let mut d = doc("autocad-2020-cad14-r2018.dxf");
    let (f, id) = d
        .folhas
        .iter()
        .enumerate()
        .find_map(|(f, fl)| {
            fl.entidades
                .iter()
                .find(|e| !matches!(e.forma, Forma2D::Janela(_)))
                .map(|e| (f, e.id))
        })
        .expect("entidade de folha");
    let (n_folha, n_modelo) = (d.folhas[f].entidades.len(), d.modelo.len());
    let r = apagar_entidades(&mut d, &so(id));
    assert!(r.mudou, "{}", r.mensagem());
    assert_eq!(d.folhas[f].entidades.len(), n_folha - 1);
    assert_eq!(d.modelo.len(), n_modelo);
}
