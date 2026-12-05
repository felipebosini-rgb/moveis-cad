//! A API uniforme dos comandos (etapa 5B): nomes, apelidos, pedidos, memória serializável e o
//! `executar` (um passo de desfazer por comando).

mod comum;

use std::collections::HashSet;

use cad2d::comandos::*;
use cad2d::documento::Documento2D;
use comum::comandos::*;
use comum::edicao::{Cena, igual};

#[test]
fn todo_comando_tem_pedidos_e_apelido_e_as_opcoes_tem_um_atalho_so() {
    let m = MemoriaDosComandos::default();
    let mut apelidos: HashSet<&str> = HashSet::new();
    for &n in NomeDoComando::TODOS {
        assert!(!n.nome().is_empty());
        assert!(
            apelidos.insert(n.apelido()),
            "apelido repetido {}",
            n.apelido()
        );
        let pedidos = n.pedidos(&m);
        assert!(!pedidos.is_empty(), "{} sem pedidos", n.nome());
        for ped in pedidos {
            let mut atalhos = HashSet::new();
            for o in &ped.opcoes {
                assert_eq!(
                    o.rotulo.chars().filter(|c| c.is_uppercase()).count(),
                    1,
                    "{}: o rótulo {} precisa de uma maiúscula (o atalho)",
                    n.nome(),
                    o.rotulo
                );
                let chave = if o.rotulo.starts_with(|c: char| c.is_ascii_digit()) {
                    o.rotulo.to_owned()
                } else {
                    o.atalho().to_string()
                };
                assert!(
                    atalhos.insert(chave),
                    "{}: atalho repetido em {}",
                    n.nome(),
                    ped.texto
                );
            }
            let linha = ped.formatar();
            assert!(linha.ends_with(':'), "{linha}");
            if !ped.opcoes.is_empty() {
                assert!(linha.contains('[') && linha.contains(']'), "{linha}");
            }
            if ped.valor_atual.is_some() {
                assert!(linha.contains('<') && linha.contains('>'), "{linha}");
            }
        }
    }
}

#[test]
fn pedidos_formatados_como_a_especificacao() {
    let m = MemoriaDosComandos {
        altura_do_texto: 3.5,
        ..MemoriaDosComandos::default()
    };
    let texto = NomeDoComando::Texto.pedidos(&m);
    assert_eq!(texto[1].formatar(), "Altura <3,5>:");
    assert_eq!(texto[2].formatar(), "Ângulo de rotação <0>:");
    let esp = NomeDoComando::Espelhar.pedidos(&m);
    assert_eq!(
        esp[3].formatar(),
        "Apagar os objetos de origem? [Sim/Não] <N>:"
    );
    let linha = NomeDoComando::Linha.pedidos(&m);
    assert_eq!(linha[0].formatar(), "Primeiro ponto:");
    assert_eq!(linha[1].formatar(), "Próximo ponto ou [Desfazer]:");
    let girar = NomeDoComando::Girar.pedidos(&m);
    assert_eq!(
        girar[2].formatar(),
        "Ângulo de rotação ou [Cópia/Referência] <0>:"
    );
    assert_eq!(numero_em_texto(18.0), "18");
    assert_eq!(numero_em_texto(2.25), "2,25");
    assert_eq!(numero_em_texto(10.0 / 3.0), "3,3333");
}

#[test]
fn apelidos_do_autocad() {
    assert_eq!(NomeDoComando::por_apelido("l"), Some(NomeDoComando::Linha));
    assert_eq!(
        NomeDoComando::por_apelido(" MI "),
        Some(NomeDoComando::Espelhar)
    );
    assert_eq!(NomeDoComando::por_apelido("RO"), Some(NomeDoComando::Girar));
    assert_eq!(
        NomeDoComando::por_apelido("espelhar"),
        Some(NomeDoComando::Espelhar)
    );
    assert_eq!(NomeDoComando::por_apelido("xyz"), None);
}

#[test]
fn memoria_serializa_e_aceita_campos_que_faltam() {
    let m = MemoriaDosComandos {
        raio_concordancia: 12.5,
        distancia_deslocamento: Some(18.0),
        modo_aparar: ModoDeAparar::Padrao,
        ..MemoriaDosComandos::default()
    };
    let json = serde_json::to_string(&m).unwrap();
    let volta: MemoriaDosComandos = serde_json::from_str(&json).unwrap();
    assert_eq!(m, volta);
    let vazia: MemoriaDosComandos = serde_json::from_str("{}").unwrap();
    assert_eq!(vazia, MemoriaDosComandos::default());
    let parcial: MemoriaDosComandos =
        serde_json::from_str(r#"{"raio_concordancia": 3.0}"#).unwrap();
    assert_eq!(parcial.raio_concordancia, 3.0);
    assert!(parcial.aparar_na_concordancia);
}

#[test]
fn executar_e_um_passo_de_desfazer_e_atualiza_a_memoria() {
    let mut d = Documento2D::novo();
    let l = faz_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    let original = d.clone();
    let mut c = Cena::nova(d);
    let ctx = ctx();
    let mut mem = MemoriaDosComandos::default();
    let cmd = Comando::Espelhar {
        ids: vec![l],
        p1: p(0.0, 0.0),
        p2: p(0.0, 1.0),
        apagar_origem: true,
        texto_legivel: false,
    };
    let r = executar(
        &mut c.projeto,
        &mut c.historico,
        c.desenho,
        &cmd,
        &ctx,
        &mut mem,
    )
    .unwrap();
    assert!(r.mudou);
    assert!(mem.apagar_origem_no_espelho && !mem.texto_legivel_no_espelho);
    assert!(c.desfazer());
    igual("um passo", c.doc(), &original);
    assert!(!c.desfazer());
    // Recusa: nada no histórico e a memória não muda.
    let mut mem2 = MemoriaDosComandos::default();
    let cmd = Comando::Escalar {
        ids: vec![l],
        base: p(0.0, 0.0),
        fator: -1.0,
        com_copia: false,
    };
    let r = executar(
        &mut c.projeto,
        &mut c.historico,
        c.desenho,
        &cmd,
        &ctx,
        &mut mem2,
    )
    .unwrap();
    assert!(!r.mudou && mem2 == MemoriaDosComandos::default());
    assert!(!c.desfazer());
}

#[test]
fn o_nome_de_cada_comando_esta_na_lista() {
    let a = p(0.0, 0.0);
    let b = p(1.0, 1.0);
    let ids = vec![];
    let todos = vec![
        Comando::Linha { a, b },
        Comando::Polilinha {
            vertices: vec![],
            fechada: false,
        },
        Comando::CirculoCentroRaio {
            centro: a,
            raio: 1.0,
        },
        Comando::Arco3P { a, m: b, b },
        Comando::Retangulo {
            c1: a,
            c2: b,
            raio_concordancia: 0.0,
        },
        Comando::Texto {
            posicao: a,
            altura: 1.0,
            rotacao: 0.0,
            valor: String::new(),
        },
        Comando::TextoMultilinha {
            posicao: a,
            altura: 1.0,
            largura_caixa: 0.0,
            valor: String::new(),
        },
        Comando::Ponto { ponto: a },
        Comando::CotaLinear {
            a: cad2d::comandos::desenho::PontoDaCota::solto(a),
            b: cad2d::comandos::desenho::PontoDaCota::solto(b),
            linha: a,
            rotacao: 0.0,
            estilo: "Standard".into(),
        },
        Comando::CotaAlinhada {
            a: cad2d::comandos::desenho::PontoDaCota::solto(a),
            b: cad2d::comandos::desenho::PontoDaCota::solto(b),
            linha: a,
            estilo: "Standard".into(),
        },
        Comando::Hachura {
            contornos: vec![],
            padrao: cad2d::comandos::desenho::PadraoDeHachura::Solido,
        },
        Comando::Mover {
            ids: ids.clone(),
            de: a,
            para: b,
        },
        Comando::Copiar {
            ids: ids.clone(),
            base: a,
            destinos: vec![],
        },
        Comando::Girar {
            ids: ids.clone(),
            centro: a,
            graus: 0.0,
            com_copia: false,
        },
        Comando::Escalar {
            ids: ids.clone(),
            base: a,
            fator: 1.0,
            com_copia: false,
        },
        Comando::Espelhar {
            ids: ids.clone(),
            p1: a,
            p2: b,
            apagar_origem: false,
            texto_legivel: true,
        },
        Comando::ArranjoRetangular {
            ids: ids.clone(),
            linhas: 1,
            colunas: 1,
            espacamento_linhas: 0.0,
            espacamento_colunas: 0.0,
        },
        Comando::ArranjoPolar {
            ids: ids.clone(),
            centro: a,
            itens: 1,
            angulo_total: 360.0,
            girar_itens: true,
        },
        Comando::Apagar { ids: ids.clone() },
        Comando::Aparar {
            arestas: vec![],
            alvos: vec![],
            shift: false,
            arestas_estendidas: false,
        },
        Comando::Estender {
            limites: vec![],
            alvos: vec![],
            shift: false,
            limites_estendidos: false,
        },
        Comando::Deslocar {
            origem: cad2d::documento::Id::novo(),
            distancia: cad2d::comandos::deslocar::Distancia::Fixa(1.0),
            lados: vec![],
            opcoes: Default::default(),
        },
        Comando::Concordar {
            a: (cad2d::documento::Id::novo(), a),
            b: (cad2d::documento::Id::novo(), b),
            raio: 1.0,
            aparar: true,
        },
        Comando::Chanfrar {
            a: (cad2d::documento::Id::novo(), a),
            b: (cad2d::documento::Id::novo(), b),
            distancia1: 1.0,
            distancia2: 1.0,
            aparar: true,
        },
        Comando::Esticar {
            ids: ids.clone(),
            janela: (a, b),
            base: a,
            destino: b,
        },
        Comando::Quebrar {
            id: cad2d::documento::Id::novo(),
            primeiro: a,
            segundo: None,
        },
        Comando::Alongar {
            alvos: vec![],
            modo: cad2d::comandos::quebrar::ModoDeAlongar::Acrescimo(1.0),
        },
        Comando::Unir { ids: ids.clone() },
        Comando::Explodir { ids: ids.clone() },
        Comando::OrdemDeDesenho {
            ids: ids.clone(),
            ordem: cad2d::comandos::ordem::Ordem::ParaFrente,
        },
        Comando::IgualarPropriedades {
            origem: cad2d::documento::Id::novo(),
            destinos: ids.clone(),
            quais: Default::default(),
        },
        Comando::MudarCamada {
            ids: ids.clone(),
            nome: "0".into(),
        },
        Comando::MudarCor {
            ids: ids.clone(),
            cor: cad2d::comandos::propriedades::CorDeEntidade::Aci(1),
        },
        Comando::MudarTipoDeLinha {
            ids,
            nome: String::new(),
        },
    ];
    let nomes: HashSet<_> = todos.iter().map(Comando::nome).collect();
    let lista: HashSet<_> = NomeDoComando::TODOS.iter().copied().collect();
    assert_eq!(
        nomes, lista,
        "cada nome tem um comando e cada comando um nome"
    );
    // Rodar cada um sobre um documento vazio nunca dá pânico.
    let ctx = ctx();
    for cmd in &todos {
        let mut d = Documento2D::novo();
        let _ = aplicar(cmd, &mut d, &ctx, &mut MemoriaDosComandos::default());
    }
}
