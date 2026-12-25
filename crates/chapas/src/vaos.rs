//! As regras de dividir, juntar e pôr prateleira num vão da receita, e de tirar um item dele.
//! **Sem tela**: usadas pelo editor do Windows (`editor::movel`) e pelo croqui do iPad, que fazem
//! a mesma conta.
//!
//! - Em erro a receita **não muda**: cada função confere tudo antes de gastar um número de nó
//!   ([`novo_no`]) ou de tocar na árvore.
//! - A frase que a pessoa lê é a de [`ErroDeVao`]; o editor a repassa sem mudar o texto.
//! - Medidas em [`Medida`] (micrômetros inteiros). A divisão em posição dada arredonda a 0,1 mm.

use std::fmt;

use modelo::{
    Conteudo, Item, Medida, PROFUNDIDADE_MAXIMA_VAOS, Parte, Receita, Sentido, Tamanho, Trecho, Vao,
};

use crate::insercao::{ItensDoVao, conferir_contra_as_prateleiras, conferir_o_destino_dos_itens};

/// Por que a mudança no vão foi recusada. As frases são as que a pessoa lê.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroDeVao {
    VaoInexistente(u32),
    VaoDividido(u32),
    VaoNaoDividido(u32),
    VaoOcupado { no: u32, motivo: &'static str },
    ItemInexistente(u32),
    ProfundidadeMaxima,
    MedidaInvalida(&'static str),
    ForaDosLimites(String),
}

impl fmt::Display for ErroDeVao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDeVao::VaoInexistente(n) => write!(f, "o vão {n} não existe neste móvel"),
            ErroDeVao::VaoDividido(n) => write!(
                f,
                "o vão {n} já está dividido; escolha uma das partes ou junte o vão antes"
            ),
            ErroDeVao::VaoNaoDividido(n) => write!(f, "o vão {n} não está dividido"),
            ErroDeVao::VaoOcupado { no, motivo } => write!(f, "o vão {no} {motivo}"),
            ErroDeVao::ItemInexistente(n) => write!(f, "o item {n} não existe neste móvel"),
            ErroDeVao::ProfundidadeMaxima => write!(
                f,
                "o móvel já tem {PROFUNDIDADE_MAXIMA_VAOS} níveis de divisão, que é o máximo"
            ),
            ErroDeVao::MedidaInvalida(m) => write!(f, "medida inválida: {m}"),
            ErroDeVao::ForaDosLimites(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for ErroDeVao {}

/// Acha o vão de número `no` dentro de `vao`, em qualquer profundidade.
pub fn achar_vao(vao: &mut Vao, no: u32) -> Option<&mut Vao> {
    if vao.no == no {
        return Some(vao);
    }
    if let Conteudo::Dividido { partes, .. } = &mut vao.conteudo {
        for p in partes {
            if let Some(v) = achar_vao(&mut p.vao, no) {
                return Some(v);
            }
        }
    }
    None
}

/// O vão de número `no` em qualquer trecho da receita.
pub fn achar_vao_na_receita(receita: &mut Receita, no: u32) -> Option<&mut Vao> {
    receita
        .trechos
        .iter_mut()
        .find_map(|t| achar_vao(&mut t.interior, no))
}

/// O vão livre de número `no` (erro se não existe ou se está dividido).
pub fn vao_livre(receita: &mut Receita, no: u32) -> Result<&mut Vec<Item>, ErroDeVao> {
    let vao = achar_vao_na_receita(receita, no).ok_or(ErroDeVao::VaoInexistente(no))?;
    match &mut vao.conteudo {
        Conteudo::Livre(itens) => Ok(itens),
        Conteudo::Dividido { .. } => Err(ErroDeVao::VaoDividido(no)),
    }
}

/// Próximo número de nó livre da receita (e o reserva).
pub fn novo_no(receita: &mut Receita) -> u32 {
    let n = receita.proximo_no;
    receita.proximo_no = receita.proximo_no.saturating_add(1);
    n
}

/// O trecho (0 = "A") cujo interior tem o vão `no`.
pub fn trecho_do_vao(receita: &Receita, no: u32) -> Option<usize> {
    receita
        .trechos
        .iter()
        .position(|t| nivel_do_vao(&t.interior, no, 1).is_some())
}

/// Os itens do vão livre `no` (vazio se o vão não existe ou está dividido), só para ler.
pub fn itens_do_vao(receita: &Receita, no: u32) -> &[Item] {
    match vao_na_receita(receita, no) {
        Some(Vao {
            conteudo: Conteudo::Livre(itens),
            ..
        }) => itens,
        _ => &[],
    }
}

/// Quantos níveis há do vão da raiz do trecho que tem o vão `no` até ele (a raiz é 1).
pub fn nivel_do_vao_na_receita(receita: &Receita, no: u32) -> Option<usize> {
    receita
        .trechos
        .iter()
        .find_map(|t| nivel_do_vao(&t.interior, no, 1))
}

/// Quantos níveis há do vão da raiz até o vão `no` (a raiz é 1).
pub fn nivel_do_vao(vao: &Vao, no: u32, nivel: usize) -> Option<usize> {
    if vao.no == no {
        return Some(nivel);
    }
    if let Conteudo::Dividido { partes, .. } = &vao.conteudo {
        for p in partes {
            if let Some(n) = nivel_do_vao(&p.vao, no, nivel + 1) {
                return Some(n);
            }
        }
    }
    None
}

/// Junta em `saida` os números do vão, dos seus itens e dos vãos dentro dele.
pub fn coletar_nos_do_vao(vao: &Vao, saida: &mut Vec<u32>) {
    saida.push(vao.no);
    match &vao.conteudo {
        Conteudo::Livre(itens) => saida.extend(itens.iter().map(Item::no)),
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                coletar_nos_do_vao(&p.vao, saida);
            }
        }
    }
}

/// O vão livre embaixo de uma prateleira fixa guardada com a face de cima a `face_de_cima` do
/// piso do vão, numa caixa de chapa de espessura `espessura`: a conta que desfaz a da edição
/// (`PrateleiraFixa`) para o painel mostrar de volta o que a pessoa digitou.
pub fn vao_livre_embaixo(face_de_cima: Medida, espessura: Medida) -> Medida {
    face_de_cima - espessura
}

/// Recusa a divisão de vão com cabideiro, como a da elevação: o tubo e os suportes são do vão
/// inteiro, e não há regra para dizer em qual parte eles ficam.
pub fn conferir_sem_cabideiro(no: u32, itens: &[Item]) -> Result<(), ErroDeVao> {
    if itens.iter().any(|i| matches!(i, Item::Cabideiro { .. })) {
        return Err(ErroDeVao::VaoOcupado {
            no,
            motivo: "tem cabideiro; tire-o antes de dividir",
        });
    }
    Ok(())
}

/// Divide o vão livre `no` em partes de `tamanhos` (da primeira à última). Confere antes de
/// mudar qualquer coisa e de gastar números de nó. Os itens do vão ficam na primeira parte
/// (na horizontal, a de cima): é o comportamento do painel, que não pede a posição da divisória.
pub fn dividir_vao(
    r: &mut Receita,
    no: u32,
    sentido: Sentido,
    tamanhos: Vec<Tamanho>,
) -> Result<(), ErroDeVao> {
    let partes = tamanhos.len();
    dividir_vao_distribuindo(r, no, sentido, tamanhos, |itens| {
        let mut por_parte = vec![Vec::new(); partes];
        por_parte[0] = itens;
        Ok(por_parte)
    })
}

/// O vão de nó `no` da receita (qualquer trecho), para ler.
pub fn vao_na_receita(r: &Receita, no: u32) -> Option<&Vao> {
    fn procurar(vao: &Vao, no: u32) -> Option<&Vao> {
        if vao.no == no {
            return Some(vao);
        }
        match &vao.conteudo {
            Conteudo::Livre(_) => None,
            Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| procurar(&p.vao, no)),
        }
    }
    r.trechos.iter().find_map(|t| procurar(&t.interior, no))
}

/// A divisão **em posição dada** (a da elevação, `EdicaoDoMovel::DividirVaoEm`). A pessoa vê
/// o vão e escolhe a posição exata da chapa, então **nenhuma peça que já está nele muda de
/// lugar sem aviso**:
///
/// - vão com **gaveteiro** (ocupa o vão inteiro, com as frentes): recusado nos dois sentidos
///   ("tire-o antes de dividir");
/// - **vertical**: os itens ficam na parte da esquerda, na mesma altura;
/// - **horizontal** (as partes vão de cima para baixo: a de cima proporcional, a de baixo
///   fixa): cada **prateleira fixa** vai para a parte onde ela está fisicamente. A altura dela é
///   medida do piso da parte, então a que fica embaixo mantém a altura (o piso é o mesmo) e a
///   que fica em cima perde `fixa + espessura` (o piso subiu), e as duas continuam
///   **exatamente na mesma posição absoluta**. A chapa nova que cortaria uma prateleira, ou
///   ficaria a menos de [`crate::insercao::FOLGA_MINIMA`] dela, é recusada, e a prateleira de altura
///   proporcional também (a posição dela depende das outras). As **prateleiras reguláveis**
///   (que se distribuem por igual no vão) vão para a parte de baixo, na mesma quantidade;
/// - a parte que recebe os itens precisa comportá-los (`conferir_o_destino_dos_itens`): a da
///   esquerda com 50 mm, na vertical; a de baixo com espaço para as reguláveis, na horizontal.
///   Senão, recusa.
///
/// `espessura` é a da chapa da caixa do trecho (a da divisória). O `DividirVao` do painel
/// (`dividir_vao`) não passa por aqui e segue como era: itens na primeira parte.
pub fn dividir_vao_em(
    r: &mut Receita,
    no: u32,
    sentido: Sentido,
    fixa: Medida,
    espessura: Medida,
) -> Result<(), ErroDeVao> {
    // Arredonda antes de conferir: 0,04 mm vira 0 (o motor gera a 0,1 mm).
    let fixa = fixa.arredondar_decimo();
    if fixa <= Medida::ZERO {
        return Err(ErroDeVao::MedidaInvalida("a parte fixa da divisão"));
    }
    if let Ok(itens) = vao_livre(r, no) {
        if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
            return Err(ErroDeVao::VaoOcupado {
                no,
                motivo: "tem gaveteiro; tire-o antes de dividir",
            });
        }
        conferir_sem_cabideiro(no, itens)?;
        // A parte que recebe os itens (a da esquerda na vertical; as reguláveis, a de baixo na
        // horizontal) tem de comportá-los: sem isso eles viram peças de poucos milímetros.
        let lidos = ItensDoVao::dos_itens(itens, espessura);
        conferir_o_destino_dos_itens(sentido, fixa, espessura, &lidos)?;
    }
    match sentido {
        Sentido::Vertical => dividir_vao(
            r,
            no,
            sentido,
            vec![Tamanho::Fixo(fixa), Tamanho::Proporcao(1)],
        ),
        Sentido::Horizontal => dividir_vao_distribuindo(
            r,
            no,
            sentido,
            vec![Tamanho::Proporcao(1), Tamanho::Fixo(fixa)],
            |itens| {
                let lidos = ItensDoVao::dos_itens(&itens, espessura);
                conferir_contra_as_prateleiras(no, "a divisória", fixa, espessura, &lidos)?;
                let (mut em_cima, mut embaixo) = (Vec::new(), Vec::new());
                for item in itens {
                    match item {
                        Item::PrateleiraFixa {
                            no: n,
                            altura: Tamanho::Fixo(h),
                        } => {
                            let topo = h.arredondar_decimo();
                            if topo - espessura >= fixa + espessura {
                                // Acima da divisória: o piso da parte de cima é a face de cima
                                // dela.
                                em_cima.push(Item::PrateleiraFixa {
                                    no: n,
                                    altura: Tamanho::Fixo(topo - (fixa + espessura)),
                                });
                            } else {
                                embaixo.push(Item::PrateleiraFixa {
                                    no: n,
                                    altura: Tamanho::Fixo(topo),
                                });
                            }
                        }
                        outro => embaixo.push(outro),
                    }
                }
                Ok(vec![em_cima, embaixo])
            },
        ),
    }
}

/// Divide o vão livre `no` em partes de `tamanhos`, entregando os itens do vão a
/// `distribuir`, que devolve os itens de cada parte (na ordem das partes) ou recusa. Nada muda
/// (nem os números de nó) se qualquer conferência falhar.
pub fn dividir_vao_distribuindo(
    r: &mut Receita,
    no: u32,
    sentido: Sentido,
    tamanhos: Vec<Tamanho>,
    distribuir: impl FnOnce(Vec<Item>) -> Result<Vec<Vec<Item>>, ErroDeVao>,
) -> Result<(), ErroDeVao> {
    let nivel = nivel_do_vao_na_receita(r, no).ok_or(ErroDeVao::VaoInexistente(no))?;
    if nivel + 1 > PROFUNDIDADE_MAXIMA_VAOS {
        return Err(ErroDeVao::ProfundidadeMaxima);
    }
    // Confere antes de gastar números de nó.
    let itens = vao_livre(r, no)?.clone();
    conferir_sem_cabideiro(no, &itens)?;
    let por_parte = distribuir(itens)?;
    debug_assert_eq!(por_parte.len(), tamanhos.len());
    let numeros: Vec<u32> = tamanhos.iter().map(|_| novo_no(r)).collect();
    let vao = achar_vao_na_receita(r, no).expect("conferido acima");
    let partes_novas: Vec<Parte> = numeros
        .into_iter()
        .zip(tamanhos)
        .zip(por_parte)
        .map(|((n, tamanho), itens)| {
            Parte::nova(
                tamanho,
                Vao {
                    no: n,
                    conteudo: Conteudo::Livre(itens),
                },
            )
        })
        .collect();
    vao.conteudo = Conteudo::Dividido {
        sentido,
        partes: partes_novas,
    };
    Ok(())
}

/// Junta o vão `no` (dividido) de volta num vão livre e vazio; a frente que cobria uma parte passa
/// a cobrir o vão inteiro. Erro = a receita não muda.
pub fn juntar_vao(r: &mut Receita, no: u32) -> Result<(), ErroDeVao> {
    let trecho = r.trecho_do_no(no).ok_or(ErroDeVao::VaoInexistente(no))?;
    let Trecho {
        interior, frentes, ..
    } = &mut r.trechos[trecho];
    let vao = achar_vao(interior, no).ok_or(ErroDeVao::VaoInexistente(no))?;
    if matches!(vao.conteudo, Conteudo::Livre(_)) {
        return Err(ErroDeVao::VaoNaoDividido(no));
    }
    let mut saem = Vec::new();
    if let Conteudo::Dividido { partes, .. } = &vao.conteudo {
        for p in partes {
            coletar_nos_do_vao(&p.vao, &mut saem);
        }
    }
    vao.conteudo = Conteudo::Livre(vec![]);
    // A frente que cobria uma parte passa a cobrir o vão inteiro; sem duplicar.
    // Duas frentes (uma porta em cada parte, por exemplo) acabariam sobre o mesmo vão e o
    // motor só gera uma: a segunda sai junto, em vez de ficar como pendência que
    // bloqueia a exportação.
    let mut frentes_vazias = Vec::new();
    let mut vao_ja_coberto = frentes.iter().any(|f| f.cobre.contains(&no));
    for f in frentes.iter_mut() {
        let cobria = f.cobre.iter().any(|n| saem.contains(n));
        f.cobre.retain(|n| !saem.contains(n));
        if cobria && !f.cobre.contains(&no) {
            if vao_ja_coberto && f.cobre.is_empty() {
                frentes_vazias.push(f.no);
                continue;
            }
            f.cobre.push(no);
            vao_ja_coberto = true;
        }
        if f.cobre.is_empty() {
            frentes_vazias.push(f.no);
        }
    }
    frentes.retain(|f| !frentes_vazias.contains(&f.no));
    Ok(())
}

/// Tira o item de número `no` do móvel (de qualquer trecho). Erro se o item não existe; a
/// receita não muda.
pub fn remover_item(r: &mut Receita, no: u32) -> Result<(), ErroDeVao> {
    if !r
        .trechos
        .iter_mut()
        .any(|t| remover_item_do_vao(&mut t.interior, no))
    {
        return Err(ErroDeVao::ItemInexistente(no));
    }
    Ok(())
}

/// Tira o item de número `no` de um vão e dos filhos dele. Devolve se achou.
fn remover_item_do_vao(vao: &mut Vao, no: u32) -> bool {
    match &mut vao.conteudo {
        Conteudo::Livre(itens) => {
            let antes = itens.len();
            itens.retain(|i| i.no() != no);
            itens.len() != antes
        }
        Conteudo::Dividido { partes, .. } => partes
            .iter_mut()
            .any(|p| remover_item_do_vao(&mut p.vao, no)),
    }
}

/// Recusa a medida que não é positiva (zero ou negativa), com a frase que diz qual é.
fn positiva(m: Medida, onde: &'static str) -> Result<Medida, ErroDeVao> {
    if m > Medida::ZERO {
        Ok(m)
    } else {
        Err(ErroDeVao::MedidaInvalida(onde))
    }
}

/// Põe uma prateleira fixa no vão livre `no`. `altura` é o vão livre embaixo dela, e a receita
/// guarda a face de cima (esse vão mais `espessura`, a da própria prateleira). Gasta um número de
/// nó e devolve o da prateleira. Erro = a receita não muda.
pub fn por_prateleira_fixa(
    r: &mut Receita,
    no: u32,
    altura: Medida,
    espessura: Medida,
) -> Result<u32, ErroDeVao> {
    let altura = positiva(altura, "o vão livre embaixo da prateleira")?;
    let proximo = r.proximo_no;
    let itens = vao_livre(r, no)?;
    if itens.iter().any(|i| matches!(i, Item::Gaveteiro { .. })) {
        return Err(ErroDeVao::VaoOcupado {
            no,
            motivo: "tem gaveteiro; tire o gaveteiro antes de pôr prateleiras",
        });
    }
    // O motor não mistura fixa e reguláveis no mesmo vão (`motor::conflitos`): o que a
    // receita não aceita, a edição recusa, em vez de deixar um erro de fabricação.
    if itens
        .iter()
        .any(|i| matches!(i, Item::PrateleirasRegulaveis { .. }))
    {
        return Err(ErroDeVao::VaoOcupado {
            no,
            motivo: "tem prateleiras reguláveis; tire-as ou divida o vão antes de pôr \
                     prateleira fixa",
        });
    }
    // O vão livre embaixo vira a face de cima: mais a espessura da própria prateleira.
    itens.push(Item::PrateleiraFixa {
        no: proximo,
        altura: Tamanho::Fixo(altura + espessura),
    });
    r.proximo_no = r.proximo_no.saturating_add(1);
    Ok(proximo)
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Base, Caixa, Id, PadraoConstrutivo, Tampo};

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    /// Uma receita de um trecho só, com `interior` como vão da caixa e `proximo_no` como o
    /// próximo número de nó.
    fn receita(interior: Vao, proximo_no: u32) -> Receita {
        let caixa = Caixa {
            largura: mm(900.0),
            altura: mm(720.0),
            profundidade: mm(560.0),
            material_caixa: Id::novo(),
            material_fundo: Id::novo(),
            material_frente: Id::novo(),
            material_fita_caixa: None,
            material_fita_frente: None,
            tampo: Tampo::Inteiro,
            base: Base::Chao,
            lateral_a_vista: [false, false],
        };
        Receita::um_trecho(
            crate::VERSAO_MOTOR,
            caixa,
            interior,
            Vec::new(),
            PadraoConstrutivo::default(),
            proximo_no,
        )
    }

    fn livre(no: u32, itens: Vec<Item>) -> Vao {
        Vao {
            no,
            conteudo: Conteudo::Livre(itens),
        }
    }

    fn prateleira(no: u32, face_de_cima: f64) -> Item {
        Item::PrateleiraFixa {
            no,
            altura: Tamanho::Fixo(mm(face_de_cima)),
        }
    }

    #[test]
    fn as_frases_sao_as_que_o_windows_mostra() {
        assert_eq!(
            ErroDeVao::VaoInexistente(7).to_string(),
            "o vão 7 não existe neste móvel"
        );
        assert_eq!(
            ErroDeVao::VaoDividido(7).to_string(),
            "o vão 7 já está dividido; escolha uma das partes ou junte o vão antes"
        );
        assert_eq!(
            ErroDeVao::VaoNaoDividido(7).to_string(),
            "o vão 7 não está dividido"
        );
        assert_eq!(
            ErroDeVao::VaoOcupado {
                no: 7,
                motivo: "tem gaveteiro; tire-o antes de dividir",
            }
            .to_string(),
            "o vão 7 tem gaveteiro; tire-o antes de dividir"
        );
        assert_eq!(
            ErroDeVao::ItemInexistente(7).to_string(),
            "o item 7 não existe neste móvel"
        );
        assert_eq!(
            ErroDeVao::ProfundidadeMaxima.to_string(),
            "o móvel já tem 16 níveis de divisão, que é o máximo"
        );
        assert_eq!(
            ErroDeVao::MedidaInvalida("a parte fixa da divisão").to_string(),
            "medida inválida: a parte fixa da divisão"
        );
        assert_eq!(ErroDeVao::ForaDosLimites("x".to_owned()).to_string(), "x");
    }

    #[test]
    fn prateleira_fixa_guarda_a_face_de_cima_e_gasta_um_no() {
        let mut r = receita(livre(1, vec![]), 2);
        let no = por_prateleira_fixa(&mut r, 1, mm(300.0), mm(18.0)).unwrap();
        assert_eq!(no, 2);
        assert_eq!(r.proximo_no, 3);
        assert_eq!(itens_do_vao(&r, 1), &[prateleira(2, 318.0)]);
    }

    #[test]
    fn recusa_nao_muda_a_receita() {
        let base = receita(livre(1, vec![]), 2);
        for altura in [0.0, -5.0] {
            let mut r = base.clone();
            assert_eq!(
                por_prateleira_fixa(&mut r, 1, mm(altura), mm(18.0)),
                Err(ErroDeVao::MedidaInvalida(
                    "o vão livre embaixo da prateleira"
                ))
            );
            assert_eq!(r, base);
        }
        let mut r = base.clone();
        assert_eq!(
            por_prateleira_fixa(&mut r, 999, mm(300.0), mm(18.0)),
            Err(ErroDeVao::VaoInexistente(999))
        );
        assert_eq!(r, base);

        let dividido = Vao {
            no: 1,
            conteudo: Conteudo::Dividido {
                sentido: Sentido::Horizontal,
                partes: vec![
                    Parte::nova(Tamanho::Proporcao(1), livre(2, vec![])),
                    Parte::nova(Tamanho::Proporcao(1), livre(3, vec![])),
                ],
            },
        };
        let base_dividida = receita(dividido, 4);
        let mut r = base_dividida.clone();
        assert_eq!(
            por_prateleira_fixa(&mut r, 1, mm(300.0), mm(18.0)),
            Err(ErroDeVao::VaoDividido(1))
        );
        assert_eq!(r, base_dividida);

        let com_regulaveis = receita(
            livre(
                1,
                vec![Item::PrateleirasRegulaveis {
                    no: 2,
                    quantidade: 3,
                    recuo: mm(20.0),
                }],
            ),
            3,
        );
        let mut r = com_regulaveis.clone();
        assert!(matches!(
            por_prateleira_fixa(&mut r, 1, mm(300.0), mm(18.0)),
            Err(ErroDeVao::VaoOcupado { no: 1, .. })
        ));
        assert_eq!(r, com_regulaveis);

        for fixa in [0.04, 0.0, -5.0] {
            let mut r = base.clone();
            assert_eq!(
                dividir_vao_em(&mut r, 1, Sentido::Vertical, mm(fixa), mm(18.0)),
                Err(ErroDeVao::MedidaInvalida("a parte fixa da divisão"))
            );
            assert_eq!(r, base);
        }
    }

    #[test]
    fn dividir_na_vertical_deixa_os_itens_na_esquerda() {
        let mut r = receita(livre(1, vec![prateleira(2, 318.0)]), 3);
        dividir_vao_em(&mut r, 1, Sentido::Vertical, mm(200.0), mm(18.0)).unwrap();
        let Conteudo::Dividido { partes, .. } = &r.trechos[0].interior.conteudo else {
            panic!("o vão devia estar dividido");
        };
        assert_eq!(partes.len(), 2);
        assert_eq!(partes[0].tamanho, Tamanho::Fixo(mm(200.0)));
        assert_eq!(
            partes[0].vao.conteudo,
            Conteudo::Livre(vec![prateleira(2, 318.0)])
        );
        assert_eq!(partes[1].tamanho, Tamanho::Proporcao(1));
        assert_eq!(partes[1].vao.conteudo, Conteudo::Livre(vec![]));
    }

    #[test]
    fn juntar_devolve_um_vao_so() {
        let mut r = receita(livre(1, vec![prateleira(2, 318.0)]), 3);
        dividir_vao_em(&mut r, 1, Sentido::Vertical, mm(200.0), mm(18.0)).unwrap();
        juntar_vao(&mut r, 1).unwrap();
        assert_eq!(r.trechos[0].interior, livre(1, vec![]));
        assert_eq!(juntar_vao(&mut r, 1), Err(ErroDeVao::VaoNaoDividido(1)));
    }
}
