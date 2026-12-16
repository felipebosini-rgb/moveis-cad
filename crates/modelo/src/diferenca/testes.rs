//! Testes da diferença: listas, documento e, sobretudo, o teste **diferencial** da validação
//! (a incremental nunca aceita o que a completa recusa, e nunca recusa o que a completa aceita).
//!
//! Os casos são gerados por mutações sorteadas de um documento válido, com uma semente fixa
//! (a mesma sequência em toda máquina), muitas delas hostis: identificador repetido (na mesma
//! lista, entre listas, entidade copiada para outra lista), camada atual inexistente, congelada
//! ou a `0` escrita, cota ligada a entidade removida ou de outra lista, janela com contorno
//! faltando, número não finito em entidade, tabela, bloco e escala.

use std::collections::HashSet;

use uuid::Uuid;

use super::*;
use crate::apresentacao::{Desenho2D, DonoDesenho};
use crate::desenho2d::{
    Bloco, Camada, Cota, Documento2D, Entidade2D, EstiloTexto, Folha, Forma2D, Janela, Linha,
    Propriedades, TipoLinha, Vetor3D,
};
use crate::erro::Erro;
use crate::id::Id;
use crate::validacao::{documento_2d, documento_incremental};

// ----------------------------------------------------------------------------------------------
// Auxiliares
// ----------------------------------------------------------------------------------------------

/// Gerador xorshift64*: mesma sequência em toda máquina, sem dependência nova.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn novo(semente: u64) -> Self {
        Rng(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn prox(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Um número de 0 a `n - 1` (0 se `n` é 0).
    fn ate(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.prox() % n as u64) as usize
        }
    }
    /// Verdadeiro uma vez em `n`.
    fn um_em(&mut self, n: u64) -> bool {
        self.prox().is_multiple_of(n)
    }
}

fn id(n: u128) -> Id<Entidade2D> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn linha(n: u128, x: f64) -> Entidade2D {
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x, 0.0, 0.0),
            fim: Vetor3D::novo(x + 1.0, 1.0, 0.0),
        }),
    }
}

fn cota_ligada(n: u128, alvos: &[Id<Entidade2D>]) -> Entidade2D {
    let mut c = Cota::default();
    for (k, a) in alvos.iter().take(4).enumerate() {
        c.ligacoes[k].entidade = Some(*a);
    }
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Cota(c),
    }
}

fn janela_com(n: u128, contorno: Option<Id<Entidade2D>>) -> Entidade2D {
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Janela(Janela {
            contorno,
            ..Janela::default()
        }),
    }
}

fn novo_id(prox: &mut u128) -> u128 {
    *prox += 1;
    *prox
}

fn desenho_com(doc: Documento2D) -> Desenho2D {
    Desenho2D {
        dono: DonoDesenho::Projeto,
        nome: "Planta".into(),
        documento: doc,
        origem: crate::OrigemDesenho::Livre,
    }
}

/// O id do desenho nos testes.
fn id_desenho() -> Id<Desenho2D> {
    Id::de_uuid(Uuid::from_u128(0xD35E))
}

/// Confere ida, volta, inverso e JSON de uma diferença de listas.
fn conferir_lista<T: Elemento + serde::Serialize + serde::de::DeserializeOwned>(
    a: &[T],
    b: &[T],
) -> DiferencaLista<T>
where
    T::Delta: serde::Serialize + serde::de::DeserializeOwned,
{
    let d = DiferencaLista::calcular(a, b);
    assert!(
        d.conferir(a, true),
        "a diferença não confere com a lista de antes"
    );
    let mut x = a.to_vec();
    d.aplicar(&mut x, true);
    assert!(x == b, "aplicar não deu a lista de depois");
    assert!(
        d.conferir(b, false),
        "a diferença não confere com a lista de depois"
    );
    let mut y = b.to_vec();
    d.aplicar(&mut y, false);
    assert!(y == a, "desfazer não deu a lista de antes");
    let inv = d.inverso();
    assert!(inv.conferir(b, true));
    let mut z = b.to_vec();
    inv.aplicar(&mut z, true);
    assert!(z == a, "o inverso não deu a lista de antes");
    let json = serde_json::to_string(&d).expect("json");
    let volta: DiferencaLista<T> = serde_json::from_str(&json).expect("ler o json");
    assert!(volta == d, "o JSON não volta igual");
    d
}

// ----------------------------------------------------------------------------------------------
// Listas
// ----------------------------------------------------------------------------------------------

/// Uma lista de `n` linhas com identificadores sequenciais a partir de `1`.
fn lista_de(n: usize) -> (Vec<Entidade2D>, u128) {
    let v: Vec<_> = (1..=n as u128).map(|k| linha(k, k as f64)).collect();
    (v, n as u128)
}

/// Uma mutação sorteada de uma lista (válida ou hostil: repete identificador).
fn mutar_lista(rng: &mut Rng, lista: &mut Vec<Entidade2D>, prox: &mut u128) {
    let n = lista.len();
    match rng.ate(12) {
        0 => {
            let p = rng.ate(n + 1);
            lista.insert(p, linha(novo_id(prox), 7.0));
        }
        1 if n > 0 => {
            lista.remove(rng.ate(n));
        }
        2 if n > 0 => {
            let p = rng.ate(n);
            if let Forma2D::Linha(l) = &mut lista[p].forma {
                l.inicio.x += 3.5;
            }
        }
        3 if n > 0 => {
            let e = lista.remove(rng.ate(n));
            let p = rng.ate(lista.len() + 1);
            lista.insert(p, e);
        }
        4 if n > 1 => {
            let (a, b) = (rng.ate(n), rng.ate(n));
            lista.swap(a, b);
        }
        5 if n > 0 => {
            let p = rng.ate(n);
            lista[p].id = id(novo_id(prox));
        }
        6 if n > 0 => {
            // Repete um identificador (hostil).
            let e = lista[rng.ate(n)].clone();
            let p = rng.ate(n + 1);
            lista.insert(p, e);
        }
        7 if n > 1 => {
            let (a, b) = (rng.ate(n), rng.ate(n));
            let (a, b) = (a.min(b), a.max(b));
            lista[a..=b].reverse();
        }
        8 if n > 0 => {
            let a = rng.ate(n);
            let b = (a + 1 + rng.ate(40)).min(n);
            lista.drain(a..b);
        }
        9 if rng.um_em(4) => lista.clear(),
        10 => {
            let p = rng.ate(n + 1);
            for k in 0..=rng.ate(40) {
                lista.insert(p + k, linha(novo_id(prox), k as f64));
            }
        }
        11 if n > 0 => {
            // Troca vários elementos de lugar e altera outros.
            for _ in 0..rng.ate(6) {
                let (a, b) = (rng.ate(n), rng.ate(n));
                lista.swap(a, b);
                if let Forma2D::Linha(l) = &mut lista[a].forma {
                    l.fim.y -= 1.0;
                }
            }
        }
        _ => {}
    }
}

#[test]
fn lista_mudanca_nenhuma_e_vazia() {
    let (a, _) = lista_de(50);
    let d = conferir_lista(&a, &a.clone());
    assert!(d.e_vazia());
}

#[test]
fn lista_so_um_alterado_e_so_um_alterado() {
    let (a, _) = lista_de(1000);
    let mut b = a.clone();
    if let Forma2D::Linha(l) = &mut b[500].forma {
        l.inicio.x += 1.0;
    }
    let d = conferir_lista(&a, &b);
    assert_eq!(
        (d.removidos.len(), d.inseridos.len(), d.alterados.len()),
        (0, 0, 1)
    );
    assert_eq!((d.alterados[0].de, d.alterados[0].em), (500, 500));
}

#[test]
fn lista_remover_inserir_e_mover_um_elemento_sao_poucas_operacoes() {
    let (a, prox) = lista_de(1000);
    // Remove um.
    let mut b = a.clone();
    b.remove(300);
    let d = conferir_lista(&a, &b);
    assert_eq!(
        (d.removidos.len(), d.inseridos.len(), d.alterados.len()),
        (1, 0, 0)
    );
    // Insere um.
    let mut b = a.clone();
    b.insert(300, linha(prox + 1, 0.0));
    let d = conferir_lista(&a, &b);
    assert_eq!(
        (d.removidos.len(), d.inseridos.len(), d.alterados.len()),
        (0, 1, 0)
    );
    // Mexe um para o fim e outro para o começo (trazer à frente, mandar para trás).
    let mut b = a.clone();
    let e = b.remove(10);
    b.push(e);
    let d = conferir_lista(&a, &b);
    assert_eq!((d.removidos.len(), d.inseridos.len()), (1, 1));
    let mut b = a.clone();
    let e = b.pop().unwrap();
    b.insert(5, e);
    let d = conferir_lista(&a, &b);
    assert_eq!((d.removidos.len(), d.inseridos.len()), (1, 1));
    // Troca um elemento por outro de identificador novo.
    let mut b = a.clone();
    b[400] = linha(prox + 2, 1.0);
    let d = conferir_lista(&a, &b);
    assert_eq!(
        (d.removidos.len(), d.inseridos.len(), d.alterados.len()),
        (1, 1, 0)
    );
    // Remove um bloco seguido, maior que a janela de busca.
    let mut b = a.clone();
    b.drain(100..400);
    let d = conferir_lista(&a, &b);
    assert_eq!((d.removidos.len(), d.inseridos.len()), (300, 0));
    // Insere um bloco seguido, maior que a janela de busca.
    let mut b = a.clone();
    for k in 0..200 {
        b.insert(100 + k, linha(prox + 10 + k as u128, 0.0));
    }
    let d = conferir_lista(&a, &b);
    assert_eq!((d.removidos.len(), d.inseridos.len()), (0, 200));
}

#[test]
fn lista_ida_e_volta_aleatoria() {
    for semente in 0..4000 {
        let mut rng = Rng::novo(semente);
        let (a, mut prox) = lista_de(rng.ate(80));
        let mut b = a.clone();
        for _ in 0..=rng.ate(4) {
            mutar_lista(&mut rng, &mut b, &mut prox);
        }
        conferir_lista(&a, &b);
    }
}

#[test]
fn lista_composicao_aleatoria_e_igual_a_aplicar_em_sequencia() {
    for semente in 0..4000 {
        let mut rng = Rng::novo(1_000_000 + semente);
        let (a, mut prox) = lista_de(rng.ate(80));
        let mut b = a.clone();
        for _ in 0..=rng.ate(3) {
            mutar_lista(&mut rng, &mut b, &mut prox);
        }
        let mut c = b.clone();
        for _ in 0..=rng.ate(3) {
            mutar_lista(&mut rng, &mut c, &mut prox);
        }
        let d1 = DiferencaLista::calcular(&a, &b);
        let d2 = DiferencaLista::calcular(&b, &c);
        let junta = d1
            .compor(&d2)
            .unwrap_or_else(|| panic!("semente {semente}: a composição recusou"));
        assert!(junta.conferir(&a, true), "semente {semente}: não confere");
        let mut x = a.clone();
        junta.aplicar(&mut x, true);
        assert!(x == c, "semente {semente}: aplicar a composição não deu C");
        assert!(junta.conferir(&c, false), "semente {semente}");
        let mut y = c.clone();
        junta.aplicar(&mut y, false);
        assert!(y == a, "semente {semente}: desfazer a composição não deu A");
    }
}

#[test]
fn lista_composicao_recusa_o_que_nao_se_segue() {
    let (a, prox) = lista_de(20);
    let mut b = a.clone();
    if let Forma2D::Linha(l) = &mut b[5].forma {
        l.inicio.x += 1.0;
    }
    let d1 = DiferencaLista::calcular(&a, &b);
    // Outra diferença que parte de uma lista diferente de `b`: o elemento 5 tem outro estado.
    let mut b2 = a.clone();
    if let Forma2D::Linha(l) = &mut b2[5].forma {
        l.inicio.x += 9.0;
    }
    let mut c2 = b2.clone();
    if let Forma2D::Linha(l) = &mut c2[5].forma {
        l.inicio.x += 1.0;
    }
    let d2 = DiferencaLista::calcular(&b2, &c2);
    assert!(
        d1.compor(&d2).is_none(),
        "o estado do alterado não se segue"
    );
    // Tamanho que não encaixa.
    let mut c3 = b.clone();
    c3.push(linha(prox + 1, 0.0));
    let mut b3 = b.clone();
    b3.pop();
    let d3 = DiferencaLista::calcular(&b3, &c3);
    assert!(d1.compor(&d3).is_none(), "tamanhos que não encaixam");
    // Elemento removido que não é o que a primeira deixou.
    let mut b4 = a.clone();
    b4.push(linha(prox + 2, 3.0));
    let d4 = DiferencaLista::calcular(&a, &b4);
    let mut c4 = a.clone();
    c4.push(linha(prox + 2, 4.0));
    let mut e4 = c4.clone();
    e4.pop();
    let d5 = DiferencaLista::calcular(&c4, &e4);
    assert!(d4.compor(&d5).is_none(), "o removido tem outro valor");
}

#[test]
fn lista_conferir_recusa_diferenca_adulterada() {
    let (a, prox) = lista_de(30);
    let mut b = a.clone();
    b.remove(3);
    b.insert(20, linha(prox + 1, 1.0));
    if let Forma2D::Linha(l) = &mut b[10].forma {
        l.inicio.x += 2.0;
    }
    let d = conferir_lista(&a, &b);
    assert!(!d.conferir(&b, true), "não confere com a lista errada");
    // Posição fora de ordem.
    let mut ruim = d.clone();
    ruim.removidos[0].de = 99;
    assert!(!ruim.conferir(&a, true));
    // Valor removido que não é o da lista.
    let mut ruim = d.clone();
    ruim.removidos[0].valor = linha(777, 0.0);
    assert!(!ruim.conferir(&a, true));
    // Posição do alterado que não bate com a tradução.
    let mut ruim = d.clone();
    ruim.alterados[0].em += 1;
    assert!(!ruim.conferir(&a, true));
    // Tamanho que não bate.
    let mut ruim = d.clone();
    ruim.depois += 1;
    assert!(!ruim.conferir(&a, true));
    // Lista curta demais.
    assert!(!d.conferir(&a[..5], true));
}

/// Revisão do PR 36, M1: tamanhos hostis (`depois` ou `antes` no máximo) não estouram a soma da
/// conferência (pânico em depuração): a diferença é recusada.
#[test]
fn lista_conferir_recusa_tamanhos_hostis_sem_panico() {
    let (a, _) = lista_de(20);
    let mut b = a.clone();
    b.remove(3);
    let d = conferir_lista(&a, &b);
    for maximo in [usize::MAX, usize::MAX - 1, usize::MAX / 2 + 1] {
        // Direto: a lista tem o tamanho do `antes`; o `depois` é gigante.
        let mut ruim = d.clone();
        ruim.depois = maximo;
        assert!(!ruim.conferir(&a, true), "depois = {maximo}");
        // Inverso: a lista tem o tamanho do `depois`; o `antes` é gigante.
        let mut ruim = d.clone();
        ruim.antes = maximo;
        assert!(!ruim.conferir(&b, false), "antes = {maximo}");
        // As duas somas no limite.
        let mut ruim = d.clone();
        ruim.antes = a.len();
        ruim.depois = maximo;
        ruim.removidos.push(Removido {
            de: 19,
            valor: a[19].clone(),
        });
        assert!(!ruim.conferir(&a, true));
    }
}

#[test]
fn lista_muitas_mudancas_refaz_a_lista_numa_passada() {
    let (a, prox) = lista_de(500);
    let mut b: Vec<_> = a.iter().step_by(2).cloned().collect();
    for k in 0..100 {
        b.insert(k * 3, linha(prox + 1 + k as u128, 1.0));
    }
    let d = conferir_lista(&a, &b);
    assert!(d.removidos.len() + d.inseridos.len() > 16);
}

// ----------------------------------------------------------------------------------------------
// Documento
// ----------------------------------------------------------------------------------------------

/// Um documento válido com modelo, cotas ligadas, blocos e folhas com janela.
fn documento_base(rng: &mut Rng, prox: &mut u128) -> Documento2D {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("A"));
    d.camadas.push(Camada::nova("B"));
    let mut congelada = Camada::nova("C");
    congelada.congelada = true;
    d.camadas.push(congelada);
    d.tipos_linha.push(TipoLinha::novo("Tracejada"));
    d.estilos_texto.push(EstiloTexto::novo("Fino"));
    for k in 0..rng.ate(40) {
        d.modelo.push(linha(novo_id(prox), k as f64));
    }
    for _ in 0..rng.ate(4) {
        if d.modelo.len() >= 2 {
            let a = d.modelo[rng.ate(d.modelo.len())].id;
            let b = d.modelo[rng.ate(d.modelo.len())].id;
            let pos = rng.ate(d.modelo.len() + 1);
            d.modelo.insert(pos, cota_ligada(novo_id(prox), &[a, b]));
        }
    }
    for b in 0..rng.ate(3) {
        let mut bloco = Bloco::novo(format!("B{b}"));
        for k in 0..rng.ate(10) {
            bloco.entidades.push(linha(novo_id(prox), k as f64));
        }
        d.blocos.push(bloco);
    }
    for f in 0..rng.ate(3) {
        let mut folha = Folha::nova(format!("F{f}"));
        folha.ordem = f as i32;
        for k in 0..rng.ate(10) {
            folha.entidades.push(linha(novo_id(prox), k as f64));
        }
        if !folha.entidades.is_empty() {
            let alvo = folha.entidades[0].id;
            folha.entidades.push(janela_com(novo_id(prox), Some(alvo)));
            folha.entidades.push(cota_ligada(novo_id(prox), &[alvo]));
        }
        d.folhas.push(folha);
    }
    d.camada_atual = match rng.ate(3) {
        0 => Some("A".into()),
        1 => Some("B".into()),
        _ => None,
    };
    d
}

/// Uma lista de entidades do documento, sorteada: o modelo, um bloco ou uma folha.
fn lista_sorteada<'a>(rng: &mut Rng, d: &'a mut Documento2D) -> &'a mut Vec<Entidade2D> {
    let (nb, nf) = (d.blocos.len(), d.folhas.len());
    match rng.ate(3 + nb + nf) {
        0..=2 => &mut d.modelo,
        k if k < 3 + nb => &mut d.blocos[k - 3].entidades,
        k => &mut d.folhas[k - 3 - nb].entidades,
    }
}

/// Uma entidade qualquer do documento (para ligar, copiar, quebrar).
fn entidade_sorteada(rng: &mut Rng, d: &Documento2D) -> Option<Entidade2D> {
    let todas: Vec<&Entidade2D> = d.listas().flatten().collect();
    (!todas.is_empty()).then(|| todas[rng.ate(todas.len())].clone())
}

/// Uma mutação sorteada do documento. Devolve o nome dela (para a mensagem de falha).
fn mutar_documento(rng: &mut Rng, d: &mut Documento2D, prox: &mut u128) -> &'static str {
    match rng.ate(30) {
        0..=2 => {
            let l = lista_sorteada(rng, d);
            mutar_lista(rng, l, prox);
            "lista"
        }
        3 => {
            // Número não finito numa entidade.
            let l = lista_sorteada(rng, d);
            if !l.is_empty() {
                let p = rng.ate(l.len());
                if let Forma2D::Linha(x) = &mut l[p].forma {
                    x.fim.y = f64::NAN;
                }
            }
            "entidade com NaN"
        }
        4 => {
            // Cota nova ligada a entidade que não existe.
            let alvo = id(novo_id(prox));
            let p = rng.ate(d.modelo.len() + 1);
            d.modelo.insert(p, cota_ligada(novo_id(prox), &[alvo]));
            "cota ligada a entidade inexistente"
        }
        5 => {
            // Cota nova ligada a entidade de outra lista.
            let alvo = d
                .folhas
                .iter()
                .flat_map(|f| f.entidades.first())
                .next()
                .or_else(|| d.blocos.iter().flat_map(|b| b.entidades.first()).next())
                .map(|e| e.id);
            if let Some(alvo) = alvo {
                let p = rng.ate(d.modelo.len() + 1);
                d.modelo.insert(p, cota_ligada(novo_id(prox), &[alvo]));
            }
            "cota ligada a entidade de outra lista"
        }
        6 => {
            // Cota nova ligada a entidade válida da mesma lista.
            if let Some(alvo) = d.modelo.first().map(|e| e.id) {
                let p = rng.ate(d.modelo.len() + 1);
                d.modelo.insert(p, cota_ligada(novo_id(prox), &[alvo]));
            }
            "cota ligada válida"
        }
        7 => {
            // Remove a entidade a que uma cota está ligada.
            let alvo = d.listas().flatten().find_map(|e| match &e.forma {
                Forma2D::Cota(c) => c.ligacoes[0].entidade,
                _ => None,
            });
            if let Some(alvo) = alvo {
                for l in std::iter::once(&mut d.modelo)
                    .chain(d.folhas.iter_mut().map(|f| &mut f.entidades))
                {
                    l.retain(|e| e.id != alvo);
                }
            }
            "remove o alvo de uma cota"
        }
        8 => {
            // O contorno da janela passa a apontar para entidade que não existe, ou volta.
            for f in &mut d.folhas {
                for e in &mut f.entidades {
                    if let Forma2D::Janela(j) = &mut e.forma {
                        j.contorno = if rng.um_em(2) {
                            Some(id(novo_id(prox)))
                        } else {
                            None
                        };
                    }
                }
            }
            "contorno da janela"
        }
        9 => {
            d.camada_atual = match rng.ate(5) {
                0 => Some("nao existe".into()),
                1 => Some("0".into()),
                2 => Some("C".into()),
                3 => Some("a".into()),
                _ => None,
            };
            "camada atual"
        }
        10 => {
            // Congela uma camada (talvez a atual).
            let k = rng.ate(d.camadas.len());
            d.camadas[k].congelada = rng.um_em(2);
            "congelar camada"
        }
        11 => {
            if rng.um_em(2) {
                d.camadas.push(Camada::nova(format!("N{}", novo_id(prox))));
            } else if d.camadas.len() > 1 {
                let k = rng.ate(d.camadas.len());
                d.camadas.remove(k);
            }
            "camadas"
        }
        12 => {
            if let Some(t) = d.tipos_linha.last_mut() {
                t.elementos
                    .push(if rng.um_em(2) { f64::INFINITY } else { 2.0 });
            }
            "tipo de linha"
        }
        13 => {
            if let Some(e) = d.estilos_texto.last_mut() {
                e.altura = if rng.um_em(2) { f64::NAN } else { 3.0 };
            }
            "estilo de texto"
        }
        14 => {
            d.escala_tipos_linha = if rng.um_em(2) { f64::NAN } else { 2.0 };
            "escala dos tipos de linha"
        }
        15 => {
            d.unidade = rng.ate(8) as i32;
            "unidade"
        }
        16 => {
            // Blocos: novo, remove, renomeia, ponto base.
            match rng.ate(5) {
                0 => {
                    let mut b = Bloco::novo(format!("N{}", novo_id(prox)));
                    for _ in 0..rng.ate(5) {
                        b.entidades.push(linha(novo_id(prox), 1.0));
                    }
                    d.blocos.push(b);
                }
                1 if !d.blocos.is_empty() => {
                    let k = rng.ate(d.blocos.len());
                    d.blocos.remove(k);
                }
                2 if !d.blocos.is_empty() => {
                    let k = rng.ate(d.blocos.len());
                    d.blocos[k].nome.push('x');
                }
                3 if !d.blocos.is_empty() => {
                    let k = rng.ate(d.blocos.len());
                    d.blocos[k].ponto_base.x = if rng.um_em(2) { f64::NAN } else { 5.0 };
                }
                _ if !d.blocos.is_empty() => {
                    let k = rng.ate(d.blocos.len());
                    d.blocos[k].descricao = "nova".into();
                }
                _ => {}
            }
            "blocos"
        }
        17 => {
            // Folhas: nova, remove, renomeia, ordem, troca de lugar.
            match rng.ate(5) {
                0 => {
                    let mut f = Folha::nova(format!("N{}", novo_id(prox)));
                    f.entidades.push(linha(novo_id(prox), 1.0));
                    d.folhas.push(f);
                }
                1 if !d.folhas.is_empty() => {
                    let k = rng.ate(d.folhas.len());
                    d.folhas.remove(k);
                }
                2 if !d.folhas.is_empty() => {
                    let k = rng.ate(d.folhas.len());
                    d.folhas[k].nome.push('x');
                }
                3 if d.folhas.len() > 1 => {
                    let (a, b) = (rng.ate(d.folhas.len()), rng.ate(d.folhas.len()));
                    d.folhas.swap(a, b);
                }
                _ if !d.folhas.is_empty() => {
                    let k = rng.ate(d.folhas.len());
                    d.folhas[k].ordem += 1;
                }
                _ => {}
            }
            "folhas"
        }
        18 => {
            // Copia uma entidade para outra lista (identificador repetido entre listas).
            if let Some(e) = entidade_sorteada(rng, d) {
                let l = lista_sorteada(rng, d);
                let p = rng.ate(l.len() + 1);
                l.insert(p, e);
            }
            "copia entidade para outra lista"
        }
        19 => {
            // Muda o identificador de uma entidade para o de outra.
            if let Some(outra) = entidade_sorteada(rng, d) {
                let l = lista_sorteada(rng, d);
                if !l.is_empty() {
                    let p = rng.ate(l.len());
                    l[p].id = outra.id;
                }
            }
            "id igual ao de outra"
        }
        20 => {
            // Move uma entidade de uma lista para outra (sai de um lugar e entra em outro).
            let origem = rng.ate(3);
            let e = match origem {
                0 if !d.modelo.is_empty() => Some(d.modelo.remove(rng.ate(d.modelo.len()))),
                1 if !d.folhas.is_empty() => {
                    let k = rng.ate(d.folhas.len());
                    if d.folhas[k].entidades.is_empty() {
                        None
                    } else {
                        let p = rng.ate(d.folhas[k].entidades.len());
                        Some(d.folhas[k].entidades.remove(p))
                    }
                }
                _ => None,
            };
            if let Some(e) = e {
                let l = lista_sorteada(rng, d);
                let p = rng.ate(l.len() + 1);
                l.insert(p, e);
            }
            "move entidade entre listas"
        }
        21 => {
            d.folha_ativa = if rng.um_em(2) { Some(rng.ate(3)) } else { None };
            d.tem_associacao = rng.um_em(2);
            d.versao_lida = format!("AC{}", rng.ate(5));
            d.legado_texto = rng.um_em(2).then(|| "legado".to_owned());
            "campos soltos"
        }
        22 => {
            // Muda a camada de uma entidade (valida).
            let l = lista_sorteada(rng, d);
            if !l.is_empty() {
                let p = rng.ate(l.len());
                l[p].comuns.camada = "A".into();
            }
            "camada de entidade"
        }
        _ => {
            let l = lista_sorteada(rng, d);
            mutar_lista(rng, l, prox);
            "lista"
        }
    }
}

/// Confere a ida e a volta da alteração de `antes` para `depois`.
fn conferir_alteracao(antes: &Desenho2D, depois: &Desenho2D) -> AlteracaoDesenho {
    let a = AlteracaoDesenho::calcular(id_desenho(), antes, depois);
    assert!(a.conferir(antes, true), "não confere com o antes");
    let mut x = antes.clone();
    a.aplicar(&mut x, true);
    assert!(x == *depois, "aplicar não deu o depois");
    assert!(a.conferir(depois, false), "não confere com o depois");
    let mut y = depois.clone();
    a.aplicar(&mut y, false);
    assert!(y == *antes, "desfazer não deu o antes");
    let json = serde_json::to_string(&a).expect("json");
    let volta: AlteracaoDesenho = serde_json::from_str(&json).expect("ler o json");
    assert!(volta == a, "o JSON não volta igual");
    a
}

/// `Entidade2D` com `NaN` não é `==` a si mesma: os casos com `NaN` não podem passar por
/// `==`; este teste só olha a validação neles.
fn tem_nan(d: &Documento2D) -> bool {
    d.primeiro_numero_invalido().is_some()
}

#[test]
fn documento_ida_e_volta_e_composicao_aleatorias() {
    for semente in 0..3000 {
        let mut rng = Rng::novo(2_000_000 + semente);
        let mut prox = 1000;
        let a = desenho_com(documento_base(&mut rng, &mut prox));
        let mut b = a.clone();
        for _ in 0..=rng.ate(3) {
            mutar_documento(&mut rng, &mut b.documento, &mut prox);
        }
        let mut c = b.clone();
        for _ in 0..=rng.ate(3) {
            mutar_documento(&mut rng, &mut c.documento, &mut prox);
        }
        if tem_nan(&a.documento) || tem_nan(&b.documento) || tem_nan(&c.documento) {
            continue;
        }
        let d1 = conferir_alteracao(&a, &b);
        let d2 = conferir_alteracao(&b, &c);
        let junta = d1
            .compor(&d2)
            .unwrap_or_else(|| panic!("semente {semente}: composição recusada"));
        assert!(junta.conferir(&a, true), "semente {semente}");
        let mut x = a.clone();
        junta.aplicar(&mut x, true);
        assert!(x == c, "semente {semente}: a composição não deu C");
        let mut y = c.clone();
        junta.aplicar(&mut y, false);
        assert!(y == a, "semente {semente}: desfazer a composição não deu A");
    }
}

#[test]
fn documento_so_o_que_mudou_entra_na_diferenca() {
    let mut prox = 1000;
    let mut rng = Rng::novo(7);
    let a = desenho_com(documento_base(&mut rng, &mut prox));
    let mut b = a.clone();
    b.documento.camada_atual = Some("B".into());
    let d = conferir_alteracao(&a, &b);
    assert!(d.documento.modelo.e_vazia());
    assert!(d.documento.blocos.e_vazia());
    assert!(d.documento.folhas.e_vazia());
    assert_eq!(
        d.documento.camada_atual.as_ref().map(|t| t.depois.clone()),
        Some(Some("B".to_owned()))
    );
    let json = serde_json::to_string(&d).unwrap();
    assert!(!json.contains("modelo"), "{json}");
    // Nada mudou: a alteração é nula.
    assert!(AlteracaoDesenho::calcular(id_desenho(), &a, &a.clone()).e_nula());
}

#[test]
fn documento_mudar_uma_entidade_de_um_bloco_e_de_uma_folha_nao_copia_o_bloco() {
    let mut prox = 1000;
    let mut rng = Rng::novo(11);
    let mut base = documento_base(&mut rng, &mut prox);
    base.blocos.push(Bloco::novo("GRANDE"));
    for k in 0..500 {
        base.blocos
            .last_mut()
            .unwrap()
            .entidades
            .push(linha(novo_id(&mut prox), k as f64));
    }
    base.folhas.push(Folha::nova("GRANDE"));
    for k in 0..500 {
        base.folhas
            .last_mut()
            .unwrap()
            .entidades
            .push(linha(novo_id(&mut prox), k as f64));
    }
    let a = desenho_com(base);
    let mut b = a.clone();
    if let Forma2D::Linha(l) = &mut b.documento.blocos.last_mut().unwrap().entidades[250].forma {
        l.inicio.x += 1.0;
    }
    if let Forma2D::Linha(l) = &mut b.documento.folhas.last_mut().unwrap().entidades[250].forma {
        l.inicio.x += 1.0;
    }
    let d = conferir_alteracao(&a, &b);
    let json = serde_json::to_string(&d).unwrap();
    assert!(json.len() < 6000, "{} bytes", json.len());
    assert_eq!(d.documento.blocos.alterados.len(), 1);
    assert_eq!(d.documento.folhas.alterados.len(), 1);
}

// ----------------------------------------------------------------------------------------------
// O teste diferencial da validação
// ----------------------------------------------------------------------------------------------

/// Rodadas do diferencial. Cada rodada sorteia um documento válido e uma ou mais mutações.
const RODADAS: u64 = 12_000;

#[test]
fn validacao_incremental_nunca_aceita_o_que_a_completa_recusa() {
    let (mut ok, mut recusados) = (0u32, 0u32);
    let mut tipos_de_erro: HashSet<String> = HashSet::new();
    for semente in 0..RODADAS {
        let mut rng = Rng::novo(3_000_000 + semente);
        let mut prox = 1000;
        let antes = desenho_com(documento_base(&mut rng, &mut prox));
        assert_eq!(
            documento_2d(id_desenho(), &antes.documento),
            Ok(()),
            "semente {semente}: o documento de base tem de ser válido"
        );
        let mut depois = antes.clone();
        // Uma mutação só: a incremental tem de dar exatamente o mesmo resultado (inclusive o
        // mesmo erro). Várias: o primeiro erro achado pode ser outro, mas aceitar ou recusar
        // tem de coincidir.
        let varias = rng.um_em(2);
        let mut nomes = Vec::new();
        for _ in 0..(if varias { 1 + rng.ate(4) } else { 1 }) {
            nomes.push(mutar_documento(&mut rng, &mut depois.documento, &mut prox));
        }
        // A diferença só se calcula (e se confere) em documento que se compara com `==`.
        let comparavel = !tem_nan(&antes.documento) && !tem_nan(&depois.documento);
        let dif = if comparavel {
            conferir_alteracao(&antes, &depois)
        } else {
            AlteracaoDesenho::calcular(id_desenho(), &antes, &depois)
        };
        let completa = documento_2d(id_desenho(), &depois.documento);
        let incremental = documento_incremental(id_desenho(), &depois.documento, &dif.documento);
        assert_eq!(
            completa.is_ok(),
            incremental.is_ok(),
            "semente {semente} ({nomes:?}): completa {completa:?}, incremental {incremental:?}"
        );
        if !varias {
            assert_eq!(
                completa, incremental,
                "semente {semente} ({nomes:?}): erros diferentes"
            );
        }
        match &completa {
            Ok(()) => ok += 1,
            Err(e) => {
                recusados += 1;
                tipos_de_erro.insert(
                    format!("{e:?}")
                        .split([' ', '{'])
                        .next()
                        .unwrap()
                        .to_owned(),
                );
            }
        }
    }
    // O teste não pode ser vazio: aceita e recusa muito, e vê todos os tipos de erro do desenho.
    assert!(ok > 1500, "só {ok} aceitos");
    assert!(recusados > 1500, "só {recusados} recusados");
    for esperado in [
        "NumeroInvalido",
        "EntidadeRepetida",
        "ReferenciaDeDesenhoInvalida",
        "CamadaAtualInvalida",
    ] {
        assert!(
            tipos_de_erro.contains(esperado),
            "o diferencial nunca viu {esperado}: {tipos_de_erro:?}"
        );
    }
}

/// Revisão do PR 36, B1: a diferença **adulterada** (vinda de um diário) que troca a chave de um
/// "alterado" (o `Id` da entidade, o nome da camada) nunca é aceita pela conferência; e, para
/// qualquer adulteração que a conferência aceite, a validação incremental dá o mesmo veredito da
/// completa sobre o documento resultante.
#[test]
fn validacao_incremental_com_diferenca_adulterada_nunca_aceita_o_que_a_completa_recusa() {
    let (mut adulteradas, mut recusadas_pela_conferencia, mut aceitas) = (0u32, 0u32, 0u32);
    for semente in 0..RODADAS {
        let mut rng = Rng::novo(7_000_000 + semente);
        let mut prox = 1000;
        let antes = desenho_com(documento_base(&mut rng, &mut prox));
        let mut depois = antes.clone();
        for _ in 0..=rng.ate(3) {
            mutar_documento(&mut rng, &mut depois.documento, &mut prox);
        }
        if tem_nan(&antes.documento) || tem_nan(&depois.documento) {
            continue;
        }
        let mut dif = conferir_alteracao(&antes, &depois);
        // Os ids que existem no desenho de antes (alvos de adulteração que repetem um `Id`).
        let existentes: Vec<Id<Entidade2D>> =
            antes.documento.listas().flatten().map(|e| e.id).collect();
        let novo = id(prox + 5_000);
        let escolhe = |rng: &mut Rng| {
            if !existentes.is_empty() && rng.um_em(2) {
                existentes[rng.ate(existentes.len())]
            } else {
                novo
            }
        };
        // Adultera o "depois" de um alterado de uma das listas (ou o nome de uma camada).
        let trocou_chave = match rng.ate(4) {
            0 if !dif.documento.modelo.alterados.is_empty() => {
                let n = dif.documento.modelo.alterados.len();
                let a = &mut dif.documento.modelo.alterados[rng.ate(n)];
                let novo_id = escolhe(&mut rng);
                let mudou = a.delta.depois.id != novo_id;
                a.delta.depois.id = novo_id;
                mudou
            }
            1 if dif
                .documento
                .blocos
                .alterados
                .iter()
                .any(|b| !b.delta.entidades.alterados.is_empty()) =>
            {
                let novo_id = escolhe(&mut rng);
                let b = dif
                    .documento
                    .blocos
                    .alterados
                    .iter_mut()
                    .find(|b| !b.delta.entidades.alterados.is_empty())
                    .expect("há");
                let a = &mut b.delta.entidades.alterados[0];
                let mudou = a.delta.depois.id != novo_id;
                a.delta.depois.id = novo_id;
                mudou
            }
            2 if dif
                .documento
                .folhas
                .alterados
                .iter()
                .any(|f| !f.delta.entidades.alterados.is_empty()) =>
            {
                let novo_id = escolhe(&mut rng);
                let f = dif
                    .documento
                    .folhas
                    .alterados
                    .iter_mut()
                    .find(|f| !f.delta.entidades.alterados.is_empty())
                    .expect("há");
                let a = &mut f.delta.entidades.alterados[0];
                let mudou = a.delta.depois.id != novo_id;
                a.delta.depois.id = novo_id;
                mudou
            }
            3 if !dif.documento.camadas.alterados.is_empty() => {
                let a = &mut dif.documento.camadas.alterados[0];
                let nome = ["A", "B", "C", "nova"][rng.ate(4)];
                let mudou = a.delta.depois.nome != nome;
                a.delta.depois.nome = nome.into();
                mudou
            }
            _ => continue,
        };
        adulteradas += 1;
        // Como viria do diário.
        let json = serde_json::to_string(&dif).expect("json");
        let dif: AlteracaoDesenho = serde_json::from_str(&json).expect("ler");
        let confere = dif.conferir(&antes, true);
        if trocou_chave {
            assert!(
                !confere,
                "semente {semente}: a conferência aceitou um alterado que troca a chave"
            );
            recusadas_pela_conferencia += 1;
            continue;
        }
        if confere {
            let mut x = antes.clone();
            dif.aplicar(&mut x, true);
            let completa = documento_2d(id_desenho(), &x.documento);
            let incremental = documento_incremental(id_desenho(), &x.documento, &dif.documento);
            assert_eq!(
                completa.is_ok(),
                incremental.is_ok(),
                "semente {semente}: completa {completa:?}, incremental {incremental:?}"
            );
            aceitas += 1;
        }
    }
    assert!(adulteradas > 300, "só {adulteradas} adulteradas");
    assert!(
        recusadas_pela_conferencia > 150,
        "só {recusadas_pela_conferencia} recusadas pela conferência"
    );
    assert!(aceitas > 10, "só {aceitas} aceitas");
}

#[test]
fn validacao_incremental_casos_hostis_nomeados() {
    let mut prox = 1000;
    let mut rng = Rng::novo(99);
    let mut base = documento_base(&mut rng, &mut prox);
    // Garante o que os casos precisam: modelo com 3 linhas, uma cota ligada a duas delas, e
    // uma folha com a janela.
    base.modelo.clear();
    for k in 0..3 {
        base.modelo.push(linha(k + 1, k as f64));
    }
    base.modelo.push(cota_ligada(10, &[id(1), id(2)]));
    base.folhas.clear();
    let mut folha = Folha::nova("F");
    folha.entidades.push(linha(20, 0.0));
    folha.entidades.push(janela_com(21, Some(id(20))));
    base.folhas.push(folha);
    base.blocos.clear();
    base.camadas.truncate(3);
    let antes = desenho_com(base);
    assert_eq!(documento_2d(id_desenho(), &antes.documento), Ok(()));

    type Mutacao = fn(&mut Documento2D);
    let casos: Vec<(&str, Mutacao)> = vec![
        ("id repetido no modelo", |d| d.modelo.push(linha(1, 5.0))),
        ("id repetido entre modelo e folha", |d| {
            d.folhas[0].entidades.push(linha(2, 5.0))
        }),
        ("id repetido entre modelo e bloco", |d| {
            let mut b = Bloco::novo("X");
            b.entidades.push(linha(3, 0.0));
            d.blocos.push(b);
        }),
        ("id de entidade mudado para o de outra", |d| {
            d.modelo[1].id = id(1)
        }),
        ("camada atual inexistente", |d| {
            d.camada_atual = Some("fantasma".into())
        }),
        ("camada atual 0 escrita", |d| {
            d.camada_atual = Some("0".into())
        }),
        ("camada atual congelada", |d| {
            d.camada_atual = Some("C".into())
        }),
        ("congela a camada atual", |d| {
            d.camada_atual = Some("A".into());
            d.camadas[1].congelada = true;
        }),
        ("apaga a camada atual", |d| {
            d.camada_atual = Some("A".into());
            d.camadas.remove(1);
        }),
        ("cota ligada a entidade removida", |d| {
            d.modelo.remove(0);
        }),
        ("cota ligada a entidade que foi para a folha", |d| {
            let e = d.modelo.remove(1);
            d.folhas[0].entidades.push(e);
        }),
        ("cota nova ligada a entidade da folha", |d| {
            d.modelo.push(cota_ligada(30, &[id(20)]))
        }),
        ("cota nova ligada a entidade inexistente", |d| {
            d.modelo.push(cota_ligada(30, &[id(999)]))
        }),
        ("janela com contorno removido", |d| {
            d.folhas[0].entidades.remove(0);
        }),
        ("janela com contorno inexistente", |d| {
            if let Forma2D::Janela(j) = &mut d.folhas[0].entidades[1].forma {
                j.contorno = Some(id(555));
            }
        }),
        ("válido: folha removida inteira", |d| {
            d.folhas.clear();
        }),
        ("NaN em entidade do modelo", |d| {
            if let Forma2D::Linha(l) = &mut d.modelo[2].forma {
                l.inicio.x = f64::NAN;
            }
        }),
        ("infinito em entidade da folha", |d| {
            if let Forma2D::Linha(l) = &mut d.folhas[0].entidades[0].forma {
                l.fim.y = f64::INFINITY;
            }
        }),
        ("NaN em entidade nova de bloco", |d| {
            let mut b = Bloco::novo("N");
            let mut e = linha(40, 0.0);
            if let Forma2D::Linha(l) = &mut e.forma {
                l.inicio.z = f64::NAN;
            }
            b.entidades.push(e);
            d.blocos.push(b);
        }),
        ("NaN no ponto base de bloco novo", |d| {
            let mut b = Bloco::novo("N");
            b.ponto_base.x = f64::NAN;
            d.blocos.push(b);
        }),
        ("NaN na escala dos tipos de linha", |d| {
            d.escala_tipos_linha = f64::NAN
        }),
        ("infinito num tipo de linha", |d| {
            d.tipos_linha[0].elementos.push(f64::INFINITY)
        }),
        ("NaN num estilo de texto", |d| {
            d.estilos_texto[0].altura = f64::NAN
        }),
        ("válido: mover uma linha", |d| {
            if let Forma2D::Linha(l) = &mut d.modelo[0].forma {
                l.inicio.x += 10.0;
            }
        }),
        ("válido: apagar uma linha sem cota", |d| {
            d.modelo.remove(2);
        }),
        ("válido: apagar a cota", |d| {
            d.modelo.remove(3);
        }),
        ("válido: camada atual existente", |d| {
            d.camada_atual = Some("B".into())
        }),
        ("válido: mover a linha ligada de lugar na lista", |d| {
            let e = d.modelo.remove(0);
            d.modelo.push(e);
        }),
    ];
    let (mut aceitos, mut recusados) = (0, 0);
    for (nome, f) in casos {
        let mut depois = antes.clone();
        f(&mut depois.documento);
        let comparavel = !tem_nan(&depois.documento);
        let dif = if comparavel {
            conferir_alteracao(&antes, &depois)
        } else {
            AlteracaoDesenho::calcular(id_desenho(), &antes, &depois)
        };
        let completa = documento_2d(id_desenho(), &depois.documento);
        let incremental = documento_incremental(id_desenho(), &depois.documento, &dif.documento);
        assert_eq!(completa, incremental, "{nome}");
        if nome.starts_with("válido") {
            assert_eq!(completa, Ok(()), "{nome}");
            aceitos += 1;
        } else {
            assert!(
                matches!(
                    completa,
                    Err(Erro::NumeroInvalido { .. }
                        | Erro::EntidadeRepetida { .. }
                        | Erro::ReferenciaDeDesenhoInvalida { .. }
                        | Erro::CamadaAtualInvalida { .. })
                ),
                "{nome}: devia ser recusado, deu {completa:?}"
            );
            recusados += 1;
        }
    }
    assert_eq!((aceitos, recusados), (6, 22));
}

/// O mesmo teste, pela **transação**: o `Projeto::transacao` (validação incremental, registro por
/// diferença) aceita exatamente o que a validação completa (a de abrir o arquivo) aceita; o que
/// aceita deixa o projeto válido por inteiro, desfazer e refazer pelo registro são exatos, e o que
/// recusa não muda nada.
#[test]
fn transacao_aceita_exatamente_o_que_a_validacao_completa_aceita() {
    use crate::projeto::Projeto;

    let (mut aceitas, mut recusadas) = (0, 0);
    for semente in 0..4000 {
        let mut rng = Rng::novo(5_000_000 + semente);
        let mut prox = 1000;
        let mut projeto = Projeto::novo("diferencial");
        let doc = documento_base(&mut rng, &mut prox);
        let (d, _) = projeto
            .transacao("novo", |tx| Ok(tx.inserir(desenho_com(doc))))
            .expect("o desenho de base é válido");
        let original = projeto.clone();

        // A mutação, igual nas duas execuções (o mesmo estado do gerador).
        let (rng_a, prox_a) = (rng.clone(), prox);
        let mut referencia = original.obter(d).unwrap().documento.clone();
        {
            let (mut rng, mut prox) = (rng_a.clone(), prox_a);
            for _ in 0..=rng.ate(3) {
                mutar_documento(&mut rng, &mut referencia, &mut prox);
            }
        }
        // O que a validação completa diz do documento novo (as outras tabelas não mudam e já
        // eram válidas, então o projeto é válido se e só se o documento é).
        let abre = documento_2d(d, &referencia).is_ok();

        let resultado = projeto.transacao("mutar", |tx| {
            let (mut rng, mut prox) = (rng_a.clone(), prox_a);
            tx.alterar(d, |x: &mut Desenho2D| {
                for _ in 0..=rng.ate(3) {
                    mutar_documento(&mut rng, &mut x.documento, &mut prox);
                }
            })
        });
        assert_eq!(
            resultado.is_ok(),
            abre,
            "semente {semente}: a transação e a validação completa discordam ({:?})",
            resultado.as_ref().err()
        );
        match resultado {
            Ok(((), registro)) => {
                aceitas += 1;
                assert_eq!(projeto.validar(), Ok(()), "semente {semente}");
                assert_eq!(
                    projeto.obter(d).unwrap().documento,
                    referencia,
                    "semente {semente}"
                );
                let depois = projeto.clone();
                if !registro.e_vazio() {
                    projeto.aplicar(&registro.inverso()).expect("desfazer");
                    assert!(projeto == original, "semente {semente}: desfazer");
                    projeto.aplicar(&registro).expect("refazer");
                    assert!(projeto == depois, "semente {semente}: refazer");
                } else {
                    assert!(projeto == original, "semente {semente}");
                }
            }
            Err(_) => {
                recusadas += 1;
                assert!(
                    projeto == original,
                    "semente {semente}: recusada mudou o projeto"
                );
            }
        }
    }
    assert!(aceitas > 600, "só {aceitas} aceitas");
    assert!(recusadas > 600, "só {recusadas} recusadas");
}
