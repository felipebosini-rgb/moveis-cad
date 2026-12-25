//! Croqui: cria o móvel a partir do retângulo riscado na parede. Sem tela.
//!
//! A pessoa risca um retângulo na face de frente (`croqui::elevacao::Face`): `x` desde o canto
//! esquerdo de quem olha, `z` desde o piso acabado do nível da face. [`criar_movel`] transforma
//! isso num móvel de verdade: a receita do ponto de partida (caixa aberta, com as chapas do
//! motor), encostado na parede, numa transação só com um passo de desfazer.
//!
//! Ordem: os números do desenho; a face é refeita do projeto (parede que andou recusa aqui);
//! depois parede e materiais são achados; medidas (arredondadas a 10 mm) e limites da caixa são
//! conferidos, e só então sai a recusa de parede sem trecho na face; por fim posição e gravação.
//! Em qualquer `Err` o projeto fica como estava.

#![forbid(unsafe_code)]

use chapas::limites::LimitesDaCaixa;
use chapas::pontos_de_partida::{self, FerragensPartida, MateriaisPartida};
use chapas::{FonteIds, Pendencia, recalcular_movel};
use croqui::elevacao::{AlvoDaFace, Face, ParedeDaFace};
use modelo::{
    Ambiente, Conteudo, Fundo, Id, LadoReferencia, Material, Medida, Movel, PontoPlanta, Projeto,
    Receita, Registro, TipoMaterial, Transformacao,
};

/// Mensagem quando o desenho não tem medida válida (e quando a caixa não é uma chapa).
const MSG_DESENHO: &str = "O desenho do móvel não é válido. Desenhe de novo.";
/// Mensagem quando a parede do desenho já não está no projeto ou não tem trecho na face.
const MSG_MUDOU: &str = "Essa parede mudou. Toque nela de novo.";
/// Maior módulo aceito em qualquer campo do desenho, em mm (100 m). Acima disso não é desenho de
/// móvel, e a conta passaria do `i32` das medidas.
const LIMITE_MODULO_MM: f64 = 100_000.0;
/// Espessura da chapa provisória da caixa, em décimos de mm (18 mm).
const ESPESSURA_CAIXA_DECIMOS: i32 = 180;
/// Espessura da chapa provisória do fundo, em décimos de mm (6 mm).
const ESPESSURA_FUNDO_DECIMOS: i32 = 60;
/// Cor da chapa provisória.
const COR_PROVISORIA: [u8; 3] = [214, 210, 202];

/// Os tipos de móvel que o retângulo pode criar. Cada um é um ponto de partida do catálogo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeMovel {
    Base,
    Aereo,
    Torre,
    Nicho,
}

impl TipoDeMovel {
    /// Na ordem da tela.
    pub const TODOS: [TipoDeMovel; 4] = [
        TipoDeMovel::Base,
        TipoDeMovel::Aereo,
        TipoDeMovel::Torre,
        TipoDeMovel::Nicho,
    ];

    /// Nome do móvel na tela e no passo de desfazer.
    pub fn nome(self) -> &'static str {
        match self {
            TipoDeMovel::Base => "Balcão",
            TipoDeMovel::Aereo => "Aéreo",
            TipoDeMovel::Torre => "Torre",
            TipoDeMovel::Nicho => "Nicho",
        }
    }

    /// Fica no piso (a base vai para `z = 0`): balcão e torre.
    pub fn no_piso(self) -> bool {
        matches!(self, TipoDeMovel::Base | TipoDeMovel::Torre)
    }
}

/// O retângulo riscado, em mm na face: `x` desde o canto esquerdo de quem olha, `z` desde o piso
/// acabado do nível da face. Os lados podem vir trocados.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retangulo {
    pub x0: f64,
    pub x1: f64,
    pub z0: f64,
    pub z1: f64,
}

/// O que foi criado.
#[derive(Clone, Debug)]
pub struct MovelCriado {
    pub movel: Id<Movel>,
    pub parede: Id<modelo::Parede>,
    pub ambiente: Id<Ambiente>,
    /// O móvel nasceu no ambiente da parede, que não é o do cômodo da face (projeto vindo do Windows).
    pub ambiente_da_parede: bool,
    pub pendencias: Vec<Pendencia>,
}

/// Cria o móvel do `tipo` no retângulo `retangulo` da `face`, encostado na parede dela. Uma
/// transação `Criar {nome}` com o registro para desfazer; as chapas saem do motor. A face é refeita
/// do projeto a partir do nível e do alvo dela: se a parede mudou, recusa.
pub fn criar_movel(
    projeto: &mut Projeto,
    face: &Face,
    tipo: TipoDeMovel,
    retangulo: &Retangulo,
    ids: &mut dyn FonteIds,
) -> Result<(MovelCriado, Registro), String> {
    // Número válido, e não maior que o limite do desenho.
    if ![retangulo.x0, retangulo.x1, retangulo.z0, retangulo.z1]
        .iter()
        .all(|v| v.is_finite() && v.abs() <= LIMITE_MODULO_MM)
    {
        return Err(MSG_DESENHO.into());
    }
    // A face é refeita do projeto: a que a pessoa tocou pode ter ficado para trás se a parede
    // andou. Os campos da `face` recebida não são usados daqui em diante.
    let face_atual = croqui::elevacao::face(projeto, face.nivel, &face.alvo)
        .map_err(|_| MSG_MUDOU.to_string())?;
    let face = &face_atual;

    let (x_a, x_b) = ordenar(retangulo.x0, retangulo.x1);
    let (z_a, z_b) = ordenar(retangulo.z0, retangulo.z1);

    // Largura, em mm e arredondada a 10 mm nas bordas; depois limitada à face.
    let esquerda = borda_esquerda(x_a, face.largura);
    let direita = borda_direita(x_b, face.largura);
    let largura_mm = ((((direita - esquerda) * 10.0) + 1e-6).floor() / 10.0).max(0.0);

    // Altura. Base e torre vão ao piso; aéreo e nicho sobem a partir do menor z.
    let topo = a_dez(z_b);
    let (z, altura_total) = if tipo.no_piso() {
        (0.0, topo)
    } else {
        let z = a_dez(z_a).max(0.0);
        (z, topo - z)
    };
    let largura_m = medida_de_mm(largura_mm);
    let altura_m = medida_de_mm(altura_total);

    // Parede e materiais são achados antes da conferência, porque o material da caixa muda a
    // conta; a recusa da parede (sem trecho na face) só sai depois da conferência.
    let candidato = escolher_parede(face, esquerda, direita);
    let ambiente_da_parede_achada = candidato
        .and_then(|p| projeto.obter(p.parede))
        .map(|p| p.ambiente);
    let plano = plano_de_materiais(projeto, ambiente_da_parede_achada, tipo);

    // Limites da caixa, conferidos antes de tocar no projeto.
    let rascunho = montar(
        tipo,
        &MateriaisPartida {
            caixa: Id::novo(),
            fundo: Id::novo(),
            frente: Id::novo(),
            fita_caixa: None,
            fita_frente: None,
        },
        &FerragensPartida::default(),
        largura_m,
        altura_m,
    );
    let pes = rascunho.trechos[0].caixa.base.altura_da_base();
    let profundidade = rascunho.trechos[0].caixa.profundidade.mm();
    let caixa_mat = valor_do_material(projeto, &plano.caixa).ok_or(MSG_DESENHO)?;
    let fundo_mat = valor_do_material(projeto, &plano.fundo).ok_or(MSG_DESENHO)?;
    let limites = LimitesDaCaixa::novo(&caixa_mat, Some(&fundo_mat)).ok_or(MSG_DESENHO)?;
    limites.conferir_medidas(Some(largura_m), Some(altura_m), None, pes)?;

    // A parede da face, e ela tem de existir no projeto.
    let parede_da_face: ParedeDaFace = candidato.ok_or(MSG_MUDOU)?;
    let parede_id = parede_da_face.parede;
    let ambiente = projeto.obter(parede_id).ok_or(MSG_MUDOU)?.ambiente;
    let elevacao = projeto.obter(face.nivel).ok_or(MSG_MUDOU)?.elevacao;

    // Posição. A reta da face vai de E (esquerdo) a D (direito), com a normal N para
    // dentro do cômodo.
    let (e_eixo, d_eixo) = match face.alvo {
        AlvoDaFace::Aresta {
            esquerdo, direito, ..
        }
        | AlvoDaFace::Solta {
            esquerdo, direito, ..
        } => (esquerdo, direito),
    };
    let (r, n) = eixos(e_eixo, d_eixo).ok_or(MSG_MUDOU)?;
    let deslocamento = match face.alvo {
        AlvoDaFace::Aresta { .. } => 0.0,
        AlvoDaFace::Solta { parede, .. } => {
            let p = projeto.obter(parede).ok_or(MSG_MUDOU)?;
            match p.lado_referencia {
                LadoReferencia::Centro => p.espessura / 2.0,
                LadoReferencia::Esquerdo | LadoReferencia::Direito => 0.0,
            }
        }
    };
    let e_face = PontoPlanta::novo(
        e_eixo.x + n[0] * deslocamento,
        e_eixo.y + n[1] * deslocamento,
    );
    // A traseira nasce encostada na face da parede: sem afastamento, só a profundidade para dentro.
    let px = e_face.x + r[0] * esquerda + n[0] * profundidade;
    let py = e_face.y + r[1] * esquerda + n[1] * profundidade;

    // A altura é relativa ao nível da face; o móvel é relativo ao piso do ambiente.
    let pz = z + elevacao - projeto.cota_do_ambiente(ambiente);
    let posicao = Transformacao {
        translacao: [px, py, pz],
        rotacao: [[r[0], -n[0], 0.0], [r[1], -n[1], 0.0], [0.0, 0.0, 1.0]],
    };

    let ambiente_da_parede = face
        .comodo
        .and_then(|c| projeto.obter(c))
        .and_then(|c| c.ambiente)
        .is_some_and(|a| a != ambiente);

    // Gravação numa transação; depois as chapas, fundidas no mesmo registro.
    let nome = tipo.nome();
    let (movel_id, mut registro) = projeto
        .transacao(&format!("Criar {nome}"), |tx| {
            let id_caixa = match &plano.caixa {
                Ref::Existente(id) => *id,
                Ref::Novo(m) => tx.inserir((**m).clone()),
            };
            let id_fundo = match &plano.fundo {
                Ref::Existente(id) => *id,
                Ref::Novo(m) => tx.inserir((**m).clone()),
            };
            let id_frente = if plano.frente_e_caixa {
                id_caixa
            } else {
                match &plano.frente {
                    Ref::Existente(id) => *id,
                    Ref::Novo(m) => tx.inserir((**m).clone()),
                }
            };
            let materiais = MateriaisPartida {
                caixa: id_caixa,
                fundo: id_fundo,
                frente: id_frente,
                fita_caixa: plano.fita_caixa,
                fita_frente: plano.fita_frente,
            };
            let mut receita = montar(tipo, &materiais, &plano.ferragens, largura_m, altura_m);
            if let Some(fundo) = plano.padrao_fundo {
                receita.padrao.fundo = fundo;
            }
            Ok(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: nome.into(),
                posicao,
                receita: Some(receita),
                ajustes: vec![],
                encostado_em: Some(parede_id),
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }))
        })
        .map_err(|e| format!("Não foi possível criar o móvel: {e}"))?;

    let (resumo, registro_chapas) = match recalcular_movel(projeto, movel_id, ids) {
        Ok(par) => par,
        Err(e) => {
            desfazer(projeto, &registro);
            return Err(format!("Não foi possível criar o móvel: {e}"));
        }
    };
    let copia_das_chapas = registro_chapas.clone();
    if let Err(e) = registro.fundir(registro_chapas) {
        desfazer(projeto, &copia_das_chapas);
        desfazer(projeto, &registro);
        return Err(format!("Não foi possível criar o móvel: {e}"));
    }

    Ok((
        MovelCriado {
            movel: movel_id,
            parede: parede_id,
            ambiente,
            ambiente_da_parede,
            pendencias: resumo.pendencias,
        },
        registro,
    ))
}

/// Um material do plano: já no projeto, ou novo (inserido na transação que cria o móvel).
#[derive(Clone)]
enum Ref {
    Existente(Id<Material>),
    Novo(Box<Material>),
}

/// Os materiais e as ferragens de partida. `frente_e_caixa`: a frente é a mesma chapa da caixa
/// (sem móvel de referência), então não se insere duas vezes.
struct Plano {
    caixa: Ref,
    fundo: Ref,
    frente: Ref,
    frente_e_caixa: bool,
    fita_caixa: Option<Id<Material>>,
    fita_frente: Option<Id<Material>>,
    ferragens: FerragensPartida,
    /// O fundo do móvel de referência (o modo de montagem combina com a espessura copiada).
    /// `None` sem referência: fica o fundo do ponto de partida.
    padrao_fundo: Option<Fundo>,
}

/// Arredonda a 10 mm (`(x/10).round()*10`).
fn a_dez(x: f64) -> f64 {
    (x / 10.0).round() * 10.0
}

/// Borda esquerda: `<= 0` vira exatamente 0; senão arredonda a 10 mm; depois limita à face.
fn borda_esquerda(x: f64, largura: f64) -> f64 {
    let v = if x <= 0.0 { 0.0 } else { a_dez(x) };
    v.clamp(0.0, largura)
}

/// Borda direita: `>= largura` vira exatamente a largura; senão arredonda a 10 mm; limita à face.
fn borda_direita(x: f64, largura: f64) -> f64 {
    let v = if x >= largura { largura } else { a_dez(x) };
    v.clamp(0.0, largura)
}

/// Medida do modelo a partir de mm já em décimos inteiros (0,1 mm).
fn medida_de_mm(mm: f64) -> Medida {
    Medida::de_decimos((mm * 10.0).round() as i32)
}

fn ordenar(a: f64, b: f64) -> (f64, f64) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A parede da face de maior sobreposição com `[esquerda, direita]` (só conta o que passa de 0);
/// empate, a de menor `x0`.
fn escolher_parede(face: &Face, esquerda: f64, direita: f64) -> Option<ParedeDaFace> {
    let mut melhor: Option<(f64, ParedeDaFace)> = None;
    for p in &face.paredes {
        let sobreposicao = direita.min(p.x1) - esquerda.max(p.x0);
        if sobreposicao <= 0.0 {
            continue;
        }
        let troca = match melhor {
            None => true,
            Some((s, q)) => {
                sobreposicao > s + 1e-9 || ((sobreposicao - s).abs() <= 1e-9 && p.x0 < q.x0)
            }
        };
        if troca {
            melhor = Some((sobreposicao, *p));
        }
    }
    melhor.map(|(_, p)| p)
}

/// Direção `r` do canto esquerdo `e` ao direito `d`, e a normal `N = (r.y, -r.x)` (para dentro).
/// Componentes a menos de 1e-12 de 0, ±1 viram exatos.
fn eixos(e: PontoPlanta, d: PontoPlanta) -> Option<([f64; 2], [f64; 2])> {
    let (dx, dy) = (d.x - e.x, d.y - e.y);
    let c = dx.hypot(dy);
    if !c.is_finite() || c <= 0.0 {
        return None;
    }
    let r = [limpa(dx / c), limpa(dy / c)];
    Some((r, [r[1], -r[0]]))
}

fn limpa(v: f64) -> f64 {
    if v.abs() < 1e-12 {
        0.0
    } else if (v - 1.0).abs() < 1e-12 {
        1.0
    } else if (v + 1.0).abs() < 1e-12 {
        -1.0
    } else {
        v
    }
}

/// O material está no projeto e não é a marca "A definir".
fn resolvido(projeto: &Projeto, id: Id<Material>) -> bool {
    projeto.obter(id).is_some_and(|m| !m.a_definir())
}

/// O móvel de referência para copiar materiais: o de maior número do ambiente da parede; sem
/// ele, o de maior número do projeto. Só vale o móvel com receita, com fundo (não `SemFundo`) e
/// com a caixa e o fundo já escolhidos; com `pede_frente` (móvel que vai ao piso), também a frente,
/// porque o rodapé é cortado com o material dela. Sem nenhum, `None`.
fn movel_de_referencia(
    projeto: &Projeto,
    ambiente: Option<Id<Ambiente>>,
    pede_frente: bool,
) -> Option<(&Movel, &Receita)> {
    let validos = || {
        projeto.moveis().iter().filter_map(|(_, m)| {
            let r = m.receita.as_ref()?;
            let t = r.trechos.first()?;
            let usa = r.padrao.fundo != Fundo::SemFundo
                && resolvido(projeto, t.caixa.material_caixa)
                && resolvido(projeto, t.caixa.material_fundo)
                && (!pede_frente || resolvido(projeto, t.caixa.material_frente));
            usa.then_some((m, r))
        })
    };
    let do_ambiente = ambiente.and_then(|a| {
        validos()
            .filter(|(m, _)| m.ambiente == a)
            .max_by_key(|(m, _)| m.numero)
    });
    do_ambiente.or_else(|| validos().max_by_key(|(m, _)| m.numero))
}

/// A chapa do projeto com esse código, se é chapa.
fn achar_chapa(projeto: &Projeto, codigo: &str) -> Option<Id<Material>> {
    projeto
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == codigo && matches!(m.tipo, TipoMaterial::Chapa { .. }))
        .map(|(id, _)| id)
}

/// Chapa provisória "a definir": 2750 × 1850 mm, sem veio, refilo 0, cor da cor provisória.
fn chapa_a_definir(nome: &str, codigo: &str, espessura_decimos: i32) -> Box<Material> {
    Box::new(Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 0,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_decimos),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: Some(COR_PROVISORIA),
        textura: None,
        aparencia: None,
    })
}

/// Materiais e ferragens do móvel de referência; sem ele, as chapas a definir.
fn plano_de_materiais(
    projeto: &Projeto,
    ambiente: Option<Id<Ambiente>>,
    tipo: TipoDeMovel,
) -> Plano {
    if let Some((_, r)) = movel_de_referencia(projeto, ambiente, tipo.no_piso()) {
        let t = &r.trechos[0];
        let itens = &r.padrao.itens;
        return Plano {
            caixa: Ref::Existente(t.caixa.material_caixa),
            fundo: Ref::Existente(t.caixa.material_fundo),
            frente: Ref::Existente(t.caixa.material_frente),
            frente_e_caixa: false,
            fita_caixa: t.caixa.material_fita_caixa,
            fita_frente: t.caixa.material_fita_frente,
            ferragens: FerragensPartida {
                minifix: itens.minifix,
                cavilha: itens.cavilha,
                parafuso: itens.parafuso,
                suporte_prateleira: itens.suporte_prateleira,
                ..FerragensPartida::default()
            },
            padrao_fundo: Some(r.padrao.fundo),
        };
    }
    let caixa = match achar_chapa(projeto, modelo::CODIGO_A_DEFINIR) {
        Some(id) => Ref::Existente(id),
        None => Ref::Novo(chapa_a_definir(
            "A definir 18 mm",
            modelo::CODIGO_A_DEFINIR,
            ESPESSURA_CAIXA_DECIMOS,
        )),
    };
    let fundo = match achar_chapa(projeto, modelo::CODIGO_A_DEFINIR_FUNDO) {
        Some(id) => Ref::Existente(id),
        None => Ref::Novo(chapa_a_definir(
            "A definir (fundo) 6 mm",
            modelo::CODIGO_A_DEFINIR_FUNDO,
            ESPESSURA_FUNDO_DECIMOS,
        )),
    };
    Plano {
        frente: caixa.clone(),
        caixa,
        fundo,
        frente_e_caixa: true,
        fita_caixa: None,
        fita_frente: None,
        ferragens: FerragensPartida::default(),
        padrao_fundo: None,
    }
}

/// O material de um plano, como valor (para conferir os limites).
fn valor_do_material(projeto: &Projeto, r: &Ref) -> Option<Material> {
    match r {
        Ref::Existente(id) => projeto.obter(*id).cloned(),
        Ref::Novo(m) => Some((**m).clone()),
    }
}

/// A receita do ponto de partida, com as medidas e a caixa aberta.
fn montar(
    tipo: TipoDeMovel,
    materiais: &MateriaisPartida,
    ferragens: &FerragensPartida,
    largura: Medida,
    altura_total: Medida,
) -> Receita {
    let mut r = match tipo {
        TipoDeMovel::Base => pontos_de_partida::balcao(materiais, ferragens),
        TipoDeMovel::Aereo => pontos_de_partida::aereo(materiais, ferragens),
        TipoDeMovel::Torre => pontos_de_partida::torre(materiais, ferragens),
        TipoDeMovel::Nicho => pontos_de_partida::nicho(materiais, ferragens),
    };
    let trecho = &mut r.trechos[0];
    trecho.caixa.largura = largura;
    trecho.caixa.altura = altura_total - trecho.caixa.base.altura_da_base();
    trecho.frentes.clear();
    trecho.interior.conteudo = Conteudo::Livre(vec![]);
    r
}

/// Desfaz um registro: aplica o inverso dele no projeto.
fn desfazer(projeto: &mut Projeto, registro: &Registro) {
    let _ = projeto.aplicar(&registro.inverso());
}
