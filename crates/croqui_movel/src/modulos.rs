//! Divide o móvel em módulos lado a lado. Sem tela: [`oferta_de_modulos`]
//! diz se a tela pode perguntar "Dividir em módulos?" e de quantos a quantos; [`dividir_movel`] cria
//! os módulos num passo só de desfazer. A conta da largura é a de `corrigir_movel` (`planejar`),
//! menos a conferência contra a chapa, que aqui é a razão da divisão.
//!
//! Móvel vazio: os módulos dividem a largura toda. Móvel com peças (porta, divisória, prateleira,
//! bancada, chapa à mão): ele fica como está, com a largura e as peças dele, e os módulos novos,
//! vazios, nascem ao lado, somando a diferença ([`AoLado`]).

use chapas::IdsAleatorios;
use chapas::limites::{Dimensao, MODULO_MINIMO, dividir_largura, largura_sem_aviso};
use chapas::{FonteIds, Pendencia};
use croqui::elevacao::{Canto, Face};
use modelo::{
    Chapa, Conteudo, Id, Material, Medida, Movel, Origem, Parede, Projeto, Registro, TipoMaterial,
};

use crate::avisos::mm;
use crate::corrigir::{
    Correcao, MudancaDoMovel, TOLERANCIA_MUDANCA, decimo, limites_da_caixa, planejar,
};
use crate::na_face::simples;
use crate::{
    LIMITE_MODULO_MM, Previa, Retangulo, TipoDeMovel, criar_com_caixa, desfazer, largura_do_traco,
    medida_de_mm, previa, recalcular_no_registro,
};

/// Mensagem quando a divisão não pode ser gravada sem perder nada.
const FALHA: &str = "Não foi possível dividir o móvel";
/// Mensagem quando os módulos ao lado de um móvel com peças não podem ser criados.
const FALHA_AO_LADO: &str = "Não foi possível criar os módulos";

/// Quando o móvel já tem peças e não se divide: ele fica como está, e os módulos novos, vazios, nascem
/// ao lado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AoLado {
    /// A largura com que o móvel fica (a que ele já tem), em mm.
    pub fica: f64,
    /// A lateral do lado da junção era à vista e deixa de ser.
    pub lateral_da_juncao: bool,
}

/// O que a tela pergunta quando a largura digitada passa da chapa.
#[derive(Clone, Debug, PartialEq)]
pub struct OfertaDeModulos {
    /// Largura total pedida, em mm.
    pub total: f64,
    /// "da chapa (2750 × 1850 mm)" ou "da chapa do fundo (...)": completa "3000 mm passa ...".
    pub limite: String,
    /// O maior módulo, em mm, só quando a chapa de `limite` não explica o mínimo (refilo ou fundo menor).
    pub cada_ate: Option<f64>,
    pub minimo: u32,
    pub maximo: u32,
    /// Com quantos módulos portas e prateleiras ficam no limite do padrão. Só quando é mais que `minimo`.
    pub sem_aviso: Option<u32>,
    /// `Some` quando o móvel tem peças: os módulos são só os novos, ao lado dele, e `minimo`, `maximo`,
    /// `cada_ate` e `sem_aviso` contam esses módulos, sobre a diferença para o móvel que fica.
    pub ao_lado: Option<AoLado>,
}

impl OfertaDeModulos {
    /// As larguras, em mm, da esquerda para a direita. Com `ao_lado`, são as dos módulos novos.
    pub fn larguras(&self, modulos: u32) -> Vec<f64> {
        dividir_largura(self.a_dividir(), modulos)
            .into_iter()
            .map(Medida::mm)
            .collect()
    }

    /// O que os módulos dividem, em `Medida`: a largura toda, ou a diferença para o móvel que fica.
    fn a_dividir(&self) -> Medida {
        let total = medida_de_mm(self.total);
        match self.ao_lado {
            // A mesma diferença que `criar_ao_lado` usa: a largura que fica exata, sem arredondar a 0,1 mm.
            Some(ao_lado) => {
                let fica =
                    Medida::de_mm(ao_lado.fica).unwrap_or_else(|| medida_de_mm(ao_lado.fica));
                total - fica
            }
            None => total,
        }
    }
}

/// Os módulos criados, da esquerda para a direita. Com o móvel que tinha peças, ele é o primeiro
/// (`Canto::Esquerdo`) ou o último (`Canto::Direito`) da lista, e os novos ficam do outro lado dele.
#[derive(Clone, Debug)]
pub struct ModulosCriados {
    pub moveis: Vec<Id<Movel>>,
    pub pendencias: Vec<Pendencia>,
}

/// O que `criar_modulos` fez.
#[derive(Clone, Debug)]
pub struct ModulosDoTraco {
    pub criados: ModulosCriados,
    /// Como em `MovelCriado`: nasceram no ambiente da parede, que não é o do cômodo da face.
    pub ambiente_da_parede: bool,
}

/// A oferta de dividir o traço `retangulo` em módulos do `tipo`. `Ok(None)`: não há oferta e vale o
/// que `previa` diz (pode criar, ou recusa). `Err`: o móvel pequeno não cria, com a frase dele (a
/// altura, por exemplo). Não grava nada: faz a conta numa cópia do projeto.
pub fn oferta_no_traco(
    projeto: &Projeto,
    face: &Face,
    tipo: TipoDeMovel,
    retangulo: &Retangulo,
) -> Result<Option<OfertaDeModulos>, String> {
    let p = previa(projeto, face, tipo, retangulo)?;
    oferta_da_previa(projeto, face, tipo, &p)
}

/// Cria `modulos` móveis do `tipo` lado a lado no traço `retangulo`, num passo só de desfazer:
/// "Criar {nome} em {n} módulos". Um móvel pequeno nasce no começo do traço (`criar_com_caixa`: a
/// parede, o ambiente e os materiais são os do traço inteiro), e depois `dividir_movel` o divide com
/// a largura do traço. Sem oferta, a recusa da prévia (ou "Esse móvel não se divide em módulos.
/// Desenhe de novo."); se o móvel pequeno não cria, a frase dele. Em `Err` o projeto fica como estava.
pub fn criar_modulos(
    projeto: &mut Projeto,
    face: &Face,
    tipo: TipoDeMovel,
    retangulo: &Retangulo,
    modulos: u32,
    ids: &mut dyn FonteIds,
) -> Result<(ModulosDoTraco, Registro), String> {
    let p = previa(projeto, face, tipo, retangulo)?;
    let Some(oferta) = oferta_da_previa(projeto, face, tipo, &p)? else {
        return Err(p
            .recusa
            .unwrap_or_else(|| "Esse móvel não se divide em módulos. Desenhe de novo.".into()));
    };
    conferir_faixa(&oferta, modulos)?;

    let (criado, mut registro) =
        criar_com_caixa(projeto, face, tipo, &p.retangulo, Some(MODULO_MINIMO), ids)?;
    let mudanca = MudancaDoMovel {
        largura: Some(oferta.total),
        ..Default::default()
    };
    let (criados, da_divisao) = match dividir_movel(
        projeto,
        face,
        criado.movel,
        &mudanca,
        Canto::Esquerdo,
        modulos,
        ids,
    ) {
        Ok(par) => par,
        Err(e) => {
            // O erro de `dividir_movel` vem com o prefixo dela; a frase de quem criou é uma só.
            desfazer(projeto, &registro);
            let motivo = e
                .strip_prefix(FALHA)
                .and_then(|r| r.strip_prefix(": "))
                .unwrap_or(&e);
            return Err(format!("Não foi possível criar o móvel: {motivo}"));
        }
    };
    let copia = da_divisao.clone();
    if let Err(e) = registro.fundir(da_divisao) {
        desfazer(projeto, &copia);
        desfazer(projeto, &registro);
        return Err(format!("Não foi possível criar o móvel: {e}"));
    }
    registro.nome = format!("Criar {} em {modulos} módulos", tipo.nome());
    Ok((
        ModulosDoTraco {
            criados,
            ambiente_da_parede: criado.ambiente_da_parede,
        },
        registro,
    ))
}

/// A oferta do traço, a partir da prévia já feita (sem gravar). `Ok(None)` se a prévia não recusa
/// ou se o traço não passa do móvel pequeno. `Err` com a frase do móvel pequeno se ele não cria na
/// cópia (a altura, por exemplo): é a frase que `criar_modulos` também diz.
fn oferta_da_previa(
    projeto: &Projeto,
    face: &Face,
    tipo: TipoDeMovel,
    p: &Previa,
) -> Result<Option<OfertaDeModulos>, String> {
    // 1. Sem recusa, a prévia já diz que pode criar: não há o que dividir.
    if p.recusa.is_none() {
        return Ok(None);
    }
    // 2. A largura total é a de `criar_movel` no traço (face refeita, fração cortada para baixo).
    // Menos que o móvel pequeno: não há oferta.
    let total = largura_do_traco(projeto, face, tipo, &p.retangulo)?;
    if total < MODULO_MINIMO {
        return Ok(None);
    }
    // 3. O móvel pequeno, com a caixa de 300 mm e o traço inteiro, numa cópia do projeto. Se ele não
    // cria (a altura, por exemplo), a frase dele é a que a pessoa lê.
    let mut copia = projeto.clone();
    let (criado, _) = criar_com_caixa(
        &mut copia,
        face,
        tipo,
        &p.retangulo,
        Some(MODULO_MINIMO),
        &mut IdsAleatorios,
    )?;
    // 4. A divisão dessa cópia com a largura total. Os erros dela (mais de 8 módulos) saem.
    let mudanca = MudancaDoMovel {
        largura: Some(total.mm()),
        ..Default::default()
    };
    oferta_de_modulos(&copia, face, criado.movel, &mudanca, Canto::Esquerdo)
}

/// Recusa com a frase de `dividir_movel` se `modulos` fica fora da faixa da oferta.
fn conferir_faixa(oferta: &OfertaDeModulos, modulos: u32) -> Result<(), String> {
    if (oferta.minimo..=oferta.maximo).contains(&modulos) {
        Ok(())
    } else {
        Err(format!(
            "Escolha de {} a {} módulos.",
            oferta.minimo, oferta.maximo
        ))
    }
}

/// A oferta de dividir `movel` da `face` com a largura de `mudanca`. `Ok(None)` quer dizer que não
/// há oferta e a pessoa segue por `corrigir_movel`. Não grava nada. Nesta ordem:
/// 1. `Ok(None)` se: a largura não foi digitada; ela não é finita ou passa de `LIMITE_MODULO_MM`; o
///    móvel não existe ou não é simples; o material da caixa não é chapa; a largura cabe na chapa; ou
///    é a que o móvel já tem. Com peças, também se a largura é menor que a dele.
/// 2. As conferências de `corrigir_movel` (canto, altura, profundidade, base, parede), sem a da
///    largura contra a chapa; recusam com as mesmas frases.
/// 3. Se o móvel fica para fora da face (já passava do canto): `Ok(None)`.
/// 4. Com peças, a diferença para o móvel que fica tem de ter um módulo (`MODULO_MINIMO`): senão `Err`.
/// 5. Sem faixa de módulos (o que se divide passa de 8 chapas): `Err` com a frase da largura e "Risque o
///    móvel em partes.".
/// 6. Quantos módulos ficam sem o aviso de porta ou de prateleira, se for mais que o mínimo.
pub fn oferta_de_modulos(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
) -> Result<Option<OfertaDeModulos>, String> {
    Ok(oferta_e_correcao(projeto, face, movel, mudanca, canto)?.map(|(oferta, _)| oferta))
}

/// Divide `movel` da `face` em `modulos` módulos lado a lado, com as outras mudanças de `mudanca`. Uma
/// transação `Dividir {nome} em {n} módulos`; depois as chapas de cada módulo, da esquerda para a
/// direita, no mesmo registro. O móvel que existia fica no primeiro lugar (`Canto::Esquerdo`) ou no
/// último (`Canto::Direito`). Com peças, a transação é `Criar {n} módulo(s) ao lado de {nome}`: o
/// móvel fica com a largura e as peças dele, e os `modulos` novos, vazios, somam a diferença ao lado.
/// Em `Err` o projeto fica como estava.
/// Nome e etiqueta postos numa peça gerada ficam no módulo que já existia; os avisos aceitos também.
pub fn dividir_movel(
    projeto: &mut Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
    modulos: u32,
    ids: &mut dyn FonteIds,
) -> Result<(ModulosCriados, Registro), String> {
    let Some((oferta, correcao)) = oferta_e_correcao(projeto, face, movel, mudanca, canto)? else {
        return Err("Esse móvel não se divide em módulos. Toque nele de novo.".into());
    };
    conferir_faixa(&oferta, modulos)?;

    if oferta.ao_lado.is_some() {
        return criar_ao_lado(projeto, movel, (&oferta, &correcao), canto, modulos, ids);
    }

    let original = projeto
        .obter(movel)
        .cloned()
        .ok_or_else(|| FALHA.to_string())?;
    let lateral = original
        .receita
        .as_ref()
        .and_then(|r| r.trechos.first())
        .map(|t| t.caixa.lateral_a_vista)
        .ok_or_else(|| FALHA.to_string())?;
    let nome = original.nome.clone();
    let n = modulos as usize;
    let do_existente = if matches!(canto, Canto::Direito) {
        n - 1
    } else {
        0
    };

    // Os lugares, da esquerda para a direita: o primeiro começa no lugar exato da correção (sem
    // arredondar, para o móvel que existe não sair do lugar), e cada um anda a soma exata das
    // larguras anteriores, em micrômetros.
    let mut lugares: Vec<(f64, f64)> = Vec::with_capacity(n);
    let mut andado = Medida::ZERO;
    for largura in dividir_larguras(oferta.total, modulos) {
        lugares.push((correcao.x0_nova + andado.mm(), largura.mm()));
        andado += largura;
    }
    // A parede de cada módulo, achada antes da transação (a transação pede o projeto inteiro).
    let paredes: Vec<Option<Id<Parede>>> = lugares
        .iter()
        .map(|(x0, l)| correcao.parede_para(projeto, *x0, *l))
        .collect();
    let nome_da_transacao = format!("Dividir {nome} em {modulos} módulos");

    let (criados, mut registro) = projeto
        .transacao(&nome_da_transacao, |tx| {
            let mut criados = Vec::with_capacity(n);
            for (i, ((x0, l), parede)) in lugares.iter().zip(&paredes).enumerate() {
                let lateral_do_i = lateral_do_modulo(lateral, i, n);
                if i == do_existente {
                    tx.alterar(movel, |mv: &mut Movel| {
                        correcao.aplicar(mv, *x0, *l, *parede);
                        com_lateral(mv, lateral_do_i);
                    })?;
                    criados.push(movel);
                } else {
                    let mut copia = original.clone();
                    correcao.aplicar(&mut copia, *x0, *l, *parede);
                    com_lateral(&mut copia, lateral_do_i);
                    copia.numero = 0;
                    copia.proximo_numero_peca = 1;
                    criados.push(tx.inserir_movel(copia));
                }
            }
            Ok(criados)
        })
        .map_err(|e| format!("{FALHA}: {e}"))?;

    let mut pendencias = Vec::new();
    for id in &criados {
        pendencias.extend(recalcular_no_registro(
            projeto,
            *id,
            &mut registro,
            ids,
            FALHA,
        )?);
    }
    Ok((
        ModulosCriados {
            moveis: criados,
            pendencias,
        },
        registro,
    ))
}

/// Cria os módulos novos, vazios, ao lado de um móvel com peças, que fica como está.
fn criar_ao_lado(
    projeto: &mut Projeto,
    movel: Id<Movel>,
    (oferta, correcao): (&OfertaDeModulos, &Correcao),
    canto: Canto,
    modulos: u32,
    ids: &mut dyn FonteIds,
) -> Result<(ModulosCriados, Registro), String> {
    // Ele fica com a largura e as peças dele, e os novos somam a diferença ao lado.
    let original = projeto
        .obter(movel)
        .cloned()
        .ok_or_else(|| FALHA_AO_LADO.to_string())?;
    let (fica, lateral) = original
        .receita
        .as_ref()
        .and_then(|r| r.trechos.first())
        .map(|t| (t.caixa.largura, t.caixa.lateral_a_vista))
        .ok_or_else(|| FALHA_AO_LADO.to_string())?;
    let n = modulos as usize;
    let direito = matches!(canto, Canto::Direito);
    let d = medida_de_mm(oferta.total) - fica;
    let larguras = dividir_largura(d, modulos);
    // A borda esquerda do conjunto, pela conta de `planejar` (com a largura toda).
    let conjunto = Medida::de_mm(correcao.x0_nova).ok_or_else(|| FALHA_AO_LADO.to_string())?;
    // Com distância que muda de fato, o que fica vai para o lugar da conta; sem ela (ou igual à atual,
    // dentro da tolerância), não sai do lugar, nem um bit.
    let distancia_muda = correcao.muda_distancia();
    let que_fica_m = if direito { conjunto + d } else { conjunto };
    let que_fica_x = if distancia_muda {
        que_fica_m.mm()
    } else {
        correcao.distancia_atual()
    };
    let parede_que_fica = if distancia_muda {
        correcao.parede_para(projeto, que_fica_x, fica.mm())
    } else {
        None
    };
    // Os novos, encostados: à direita do que fica, ou à esquerda dele, a partir da borda do conjunto.
    let inicio = if direito { conjunto } else { conjunto + fica };
    let mut posicoes = Vec::with_capacity(n);
    let mut andado = inicio;
    for l in larguras {
        posicoes.push((
            andado,
            l,
            correcao.parede_para(projeto, andado.mm(), l.mm()),
        ));
        andado += l;
    }
    let g_do_que_fica = if direito { n } else { 0 };
    let nome = original.nome.clone();
    let nome_da_transacao = if modulos == 1 {
        format!("Criar 1 módulo ao lado de {nome}")
    } else {
        format!("Criar {modulos} módulos ao lado de {nome}")
    };
    let (criados, mut registro) = projeto
        .transacao(&nome_da_transacao, |tx| {
            tx.alterar(movel, |mv: &mut Movel| {
                correcao.aplicar(mv, que_fica_x, fica.mm(), parede_que_fica);
                com_largura(mv, fica);
                com_lateral(mv, lateral_do_modulo(lateral, g_do_que_fica, n + 1));
            })?;
            let mut novos = Vec::with_capacity(n);
            for (i, (x0, l, parede)) in posicoes.iter().enumerate() {
                let g = if direito { i } else { i + 1 };
                let mut copia = modulo_novo(&original);
                correcao.aplicar(&mut copia, x0.mm(), l.mm(), *parede);
                com_largura(&mut copia, *l);
                com_lateral(&mut copia, lateral_do_modulo(lateral, g, n + 1));
                novos.push(tx.inserir_movel(copia));
            }
            Ok(if direito {
                [novos, vec![movel]].concat()
            } else {
                [vec![movel], novos].concat()
            })
        })
        .map_err(|e| format!("{FALHA_AO_LADO}: {e}"))?;

    // As chapas: as dos novos, sempre; as do que fica, só se a receita dele mudou.
    let mudou_a_receita = projeto
        .obter(movel)
        .is_some_and(|mv| mv.receita != original.receita);
    let mut pendencias = Vec::new();
    for id in &criados {
        if *id != movel || mudou_a_receita {
            pendencias.extend(recalcular_no_registro(
                projeto,
                *id,
                &mut registro,
                ids,
                FALHA_AO_LADO,
            )?);
        }
    }
    Ok((
        ModulosCriados {
            moveis: criados,
            pendencias,
        },
        registro,
    ))
}

/// A oferta e a correção que a divisão aplica: as mesmas contas de `oferta_de_modulos`.
fn oferta_e_correcao(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
    mudanca: &MudancaDoMovel,
    canto: Canto,
) -> Result<Option<(OfertaDeModulos, Correcao)>, String> {
    // 1. Largura digitada, finita e no limite do desenho; móvel simples, de caixa de chapa, que passa
    // da chapa.
    let Some(largura) = mudanca
        .largura
        .filter(|v| v.is_finite() && v.abs() <= LIMITE_MODULO_MM)
    else {
        return Ok(None);
    };
    let total = decimo(largura);
    let Some(mv) = projeto.obter(movel) else {
        return Ok(None);
    };
    let Some((receita, trecho)) = mv
        .receita
        .as_ref()
        .and_then(|r| r.trechos.first().map(|t| (r, t)))
    else {
        return Ok(None);
    };
    if !simples(mv) {
        return Ok(None);
    }
    let vazio = e_vazio(projeto, movel, mv);
    let Some(limites) = limites_da_caixa(projeto, receita, trecho) else {
        return Ok(None);
    };
    let total_m = medida_de_mm(total);
    let Some(limite) = limites.chapa_que_limita(total_m) else {
        return Ok(None);
    };
    let fica = trecho.caixa.largura;
    // A largura digitada é a que o móvel já tem (a tolerância de `planejar`), ou, com peças, é menor
    // que a dele: não há o que dividir.
    if (total - fica.mm()).abs() < TOLERANCIA_MUDANCA || (!vazio && total < fica.mm()) {
        return Ok(None);
    }

    // 2. As conferências de `corrigir_movel`, menos a largura contra a chapa.
    let correcao = planejar(projeto, face, movel, mudanca, canto, true)?;

    // 3. A largura tem de mudar de fato, e o móvel não pode ficar para fora da face (mesmo que já
    // passasse do canto antes): aí não há divisão, quem segue é `corrigir_movel`.
    if !correcao.muda_largura() || correcao.passa_da_face() {
        return Ok(None);
    }

    // 4. O que se divide: a largura toda, ou, com peças, a diferença para o móvel que fica.
    let (a_dividir, ao_lado) = if vazio {
        (total_m, None)
    } else {
        let diferenca = total_m - fica;
        if diferenca < MODULO_MINIMO {
            return Err(format!(
                "Este móvel já tem peças por dentro e não é dividido. A diferença de {} mm é menor que um módulo (mínimo {} mm).",
                mm(diferenca.mm()),
                mm(MODULO_MINIMO.mm())
            ));
        }
        let lateral = trecho.caixa.lateral_a_vista;
        let juncao = if matches!(canto, Canto::Direito) {
            lateral[0]
        } else {
            lateral[1]
        };
        (
            diferenca,
            Some(AoLado {
                fica: fica.mm(),
                lateral_da_juncao: juncao,
            }),
        )
    };

    // 5. De quantos a quantos módulos a divisão cabe na chapa.
    let Some(faixa) = limites.faixa_de_modulos(a_dividir) else {
        return match limites.conferir(Dimensao::Largura, total_m) {
            Err(frase) => Err(format!("{frase} Risque o móvel em partes.")),
            Ok(()) => Ok(None),
        };
    };

    // 6. Quantos módulos ficam sem o aviso de porta ou de prateleira.
    let sem_aviso = espessura_da_chapa(projeto, trecho.caixa.material_caixa)
        .and_then(|espessura| largura_sem_aviso(&receita.padrao.limites, espessura, Some(2), true))
        .and_then(|sem| faixa.sem_aviso(a_dividir, sem))
        .filter(|&n| n > faixa.minimo);

    let oferta = OfertaDeModulos {
        total,
        limite,
        cada_ate: limites.limite_a_explicar(a_dividir).map(Medida::mm),
        minimo: faixa.minimo,
        maximo: faixa.maximo,
        sem_aviso,
        ao_lado,
    };
    Ok(Some((oferta, correcao)))
}

/// Móvel vazio: nada que a pessoa pôs além do ponto de partida. Só ele se divide sem perder nada.
fn e_vazio(projeto: &Projeto, id: Id<Movel>, mv: &Movel) -> bool {
    let Some(trecho) = mv.receita.as_ref().and_then(|r| r.trechos.first()) else {
        return false;
    };
    // As chapas deste móvel, para ver se alguma ferragem à mão de outro móvel as prende.
    let deste: Vec<Id<Chapa>> = projeto.chapas_do_movel(id).map(|(c, _)| c).collect();
    crate::na_face::simples(mv)
        && trecho.frentes.is_empty()
        && matches!(&trecho.interior.conteudo, Conteudo::Livre(itens) if itens.is_empty())
        && mv.bancada.is_none()
        && projeto
            .chapas_do_movel(id)
            .all(|(_, c)| !matches!(c.origem, Origem::Manual))
        && projeto
            .ferragens_do_movel(id)
            .all(|(_, f)| !matches!(f.origem, Origem::Manual))
        && !projeto.ferragens().iter().any(|(_, f)| {
            matches!(f.origem, Origem::Manual) && f.chapas.iter().any(|c| deste.contains(c))
        })
}

/// A espessura da chapa `material`, se é chapa.
fn espessura_da_chapa(projeto: &Projeto, material: Id<Material>) -> Option<Medida> {
    match &projeto.obter(material)?.tipo {
        TipoMaterial::Chapa { espessura, .. } => Some(*espessura),
        _ => None,
    }
}

/// As larguras da divisão, em `Medida`, da esquerda para a direita (a mesma conta da faixa).
fn dividir_larguras(total_mm: f64, modulos: u32) -> Vec<Medida> {
    dividir_largura(medida_de_mm(total_mm), modulos)
}

/// A lateral a vista do módulo `i` de `n`: a esquerda do primeiro e a direita do último guardam o
/// valor que o móvel tinha; as da junção ficam `false`.
fn lateral_do_modulo(lateral: [bool; 2], i: usize, n: usize) -> [bool; 2] {
    [i == 0 && lateral[0], i + 1 == n && lateral[1]]
}

/// Põe a lateral a vista na caixa do móvel.
fn com_lateral(mv: &mut Movel, lateral: [bool; 2]) {
    if let Some(trecho) = mv.receita.as_mut().and_then(|r| r.trechos.first_mut()) {
        trecho.caixa.lateral_a_vista = lateral;
    }
}

/// Põe a largura exata, em micrômetros, na caixa do móvel (sem passar pelo arredondamento a 0,1 mm).
fn com_largura(mv: &mut Movel, largura: Medida) {
    if let Some(trecho) = mv.receita.as_mut().and_then(|r| r.trechos.first_mut()) {
        trecho.caixa.largura = largura;
    }
}

/// O módulo novo ao lado de um móvel com peças: a cópia dele, sem frentes, sem peças no interior, sem
/// bancada, com a numeração do começo. O `no` do interior é o mesmo.
fn modulo_novo(original: &Movel) -> Movel {
    let mut copia = original.clone();
    copia.numero = 0;
    copia.proximo_numero_peca = 1;
    copia.bancada = None;
    if let Some(trecho) = copia.receita.as_mut().and_then(|r| r.trechos.first_mut()) {
        trecho.frentes.clear();
        trecho.interior.conteudo = Conteudo::Livre(vec![]);
    }
    copia
}
