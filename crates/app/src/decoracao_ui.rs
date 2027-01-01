//! O painel numérico da decoração selecionada (PR 6b do acervo), na bandeja direita: X, Y e altura da
//! base (mm) e o giro em Z (graus), com os botões −90° e +90°.
//!
//! A conta (o centro da caixa do modelo como referência, o giro e a translação) mora no `editor`
//! (`Sessao::posicionar_decoracao`). Aqui se lê o texto digitado, se monta o espelho na interface e se
//! traduz cada Enter ou clique de giro numa chamada da sessão. Cada Enter aplica um campo, num passo de
//! desfazer ("Mover <nome>"); o campo digitado e não aplicado fica até o valor mudar por fora.

use editor::bandejas::{ResumoSelecao, TipoSelecao};
use editor::{Alvo, Balde, Item, Sessao, ler_posicao};
use modelo::{Id, ObjetoMalha};
use slint::ComponentHandle;

use crate::arquivo_ui::Ctx;
use crate::{DecoracaoUi, Estado, Janela, ModeloLivreUi};

/// Os campos do painel, pelo número que o Slint manda (`campo` em `decoracao.slint`).
const CAMPO_X: i32 = 0;
const CAMPO_Y: i32 = 1;
const CAMPO_BASE: i32 = 2;
const CAMPO_GIRO: i32 = 3;

const SEM_DECORACAO: &str = "Selecione uma decoração com modelo.";

/// Liga os callbacks do painel (Enter num campo e os botões de giro).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<DecoracaoUi>();
    {
        let ctx = ctx.clone();
        ui.on_aplicar(move |campo, texto| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = aplicar_campo(&mut e.projeto.sessao, campo, texto.as_str());
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_girar(move |graus| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = girar(&mut e.projeto.sessao, f64::from(graus));
                concluir(app, e, resultado);
            });
        });
    }
    {
        let ctx = ctx.clone();
        app.global::<ModeloLivreUi>().on_inserir(move || {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = e.projeto.sessao.inserir_modelo_livre().map(|_| ());
                if let Err(erro) = &resultado {
                    e.projeto.sessao.definir_mensagem(format!(
                        "Não foi possível inserir o modelo livre: {erro}"
                    ));
                }
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_editar_livre(move || {
            ctx.com_estado_e_janela(|app, e| {
                // O mesmo que o duplo clique e o Enter: entra no modo do modelo livre selecionado.
                crate::edicao_livre_ui::entrar_pelo_botao(&mut e.projeto.sessao);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_agrupar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.projeto.sessao.agrupar_escolhidos_livres();
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_material(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                escolher_material_do_balde(&mut e.projeto.sessao, indice);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_desagrupar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.projeto.sessao.desagrupar_escolhidos_livres();
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_grupo(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.projeto.sessao.abrir_grupo_escolhido();
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar_grupo(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.projeto.sessao.fechar_grupo();
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_apagar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Err(motivo) = apagar_modelo_livre_selecionado(&mut e.projeto.sessao) {
                    e.projeto.sessao.definir_mensagem(format!(
                        "Não foi possível apagar o modelo livre: {motivo}"
                    ));
                }
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_por_luminaria(move || {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = por_luminaria_selecionada(&mut e.projeto.sessao);
                if resultado.is_ok() {
                    e.realista.luzes = e.projeto.sessao.luzes_realista();
                }
                concluir(app, e, resultado);
            });
        });
    }
    crate::encaixe_ui::ligar(ctx);
}

/// O clique numa linha da lista do Pintar: 0 é "Sem material" (`Balde::SemMaterial`); `i` é o material de índice `i - 1`
/// de `materiais_para_pintar()`. Fora da faixa, não muda nada.
pub fn escolher_material_do_balde(s: &mut Sessao, indice: i32) {
    if indice == 0 {
        s.escolher_no_balde(Balde::SemMaterial);
        return;
    }
    let Some(posicao) = indice.checked_sub(1).and_then(|p| usize::try_from(p).ok()) else {
        return;
    };
    let Some(material) = s.materiais_para_pintar().get(posicao).map(|m| m.id) else {
        return;
    };
    s.escolher_no_balde(Balde::Material(material));
}

/// Uma recusa vai para a barra de status (a sessão já não mudou nada); o desenho segue.
fn concluir(app: &Janela, e: &mut Estado, resultado: Result<(), String>) {
    if let Err(motivo) = resultado {
        e.projeto
            .sessao
            .definir_mensagem(format!("Não foi possível mover o objeto: {motivo}"));
    }
    crate::redesenhar(app, e);
}

/// A decoração selecionada, se é só uma.
fn decoracao_unica(s: &Sessao) -> Option<Id<ObjetoMalha>> {
    let mut itens = s.selecao().itens();
    match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => Some(id),
        _ => None,
    }
}

/// O objeto de movimento selecionado (uma decoração com modelo ou um modelo livre), se é só um.
fn alvo_unico(s: &Sessao) -> Option<Alvo> {
    let mut itens = s.selecao().itens();
    match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => Some(Alvo::Decoracao(id)),
        (Some(Item::ModeloLivre(id)), None) => Some(Alvo::ModeloLivre(id)),
        _ => None,
    }
}

/// Põe o alvo na posição pedida (a conta é a da sessão, igual para decoração e modelo livre).
fn posicionar(
    s: &mut Sessao,
    alvo: Alvo,
    x: f64,
    y: f64,
    base: f64,
    giro: f64,
) -> Result<(), String> {
    let resultado = match alvo {
        Alvo::Decoracao(id) => s.posicionar_decoracao(id, x, y, base, giro),
        Alvo::ModeloLivre(id) => s.posicionar_modelo_livre(id, x, y, base, giro),
    };
    resultado.map_err(|e| e.to_string())
}

/// Aplica o texto digitado num campo (X, Y e altura da base em mm, ou o giro em graus). Os outros
/// valores ficam como a decoração já os tem. Recusa, sem mudar nada, o texto que não é número.
pub fn aplicar_campo(s: &mut Sessao, campo: i32, texto: &str) -> Result<(), String> {
    let alvo = alvo_unico(s).ok_or(SEM_DECORACAO)?;
    let (mut x, mut y, mut base, mut giro) = s
        .posicao_do_alvo(alvo)
        .ok_or("o modelo não está no projeto aberto")?;
    let valor = match campo {
        CAMPO_GIRO => ler_graus(texto)?,
        CAMPO_X | CAMPO_Y | CAMPO_BASE => {
            let nome = nome_do_campo(campo);
            ler_posicao(texto).map_err(|e| format!("{nome}: {e}"))?
        }
        _ => return Err("campo desconhecido".into()),
    };
    match campo {
        CAMPO_X => x = valor,
        CAMPO_Y => y = valor,
        CAMPO_BASE => base = valor,
        _ => giro = valor,
    }
    posicionar(s, alvo, x, y, base, giro)
}

/// Apaga o modelo livre selecionado (um passo de desfazer). Sem um modelo livre só selecionado, recusa.
pub fn apagar_modelo_livre_selecionado(s: &mut Sessao) -> Result<(), String> {
    let itens: Vec<Item> = s.selecao().itens().collect();
    match itens.as_slice() {
        [Item::ModeloLivre(id)] => s.apagar_modelo_livre(*id).map_err(|e| e.to_string()),
        _ => Err("selecione só um modelo livre".into()),
    }
}

/// A tecla Delete com o foco na vista 3D: apaga o modelo livre selecionado, e só ele (a decoração não se apaga
/// por aqui; isso não é deste passo). `None` se a seleção não é um modelo livre só, e então a tecla não faz nada.
pub fn apagar_pela_tecla(s: &mut Sessao) -> Option<Result<(), String>> {
    let so_modelo_livre = matches!(
        s.selecao().itens().collect::<Vec<_>>().as_slice(),
        [Item::ModeloLivre(_)]
    );
    so_modelo_livre.then(|| apagar_modelo_livre_selecionado(s))
}

/// Gira a decoração selecionada em `graus` (somados ao giro atual) em torno do centro da caixa.
pub fn girar(s: &mut Sessao, graus: f64) -> Result<(), String> {
    let alvo = alvo_unico(s).ok_or(SEM_DECORACAO)?;
    let (x, y, base, giro) = s
        .posicao_do_alvo(alvo)
        .ok_or("o modelo não está no projeto aberto")?;
    posicionar(s, alvo, x, y, base, giro + graus)
}

/// Espelha o painel: com a posição da decoração selecionada (`Some`), mostra os campos; sem ela
/// (nada selecionado, ou a decoração sem modelo), o painel fica desligado. Os textos só mudam quando
/// o valor muda: um campo digitado e ainda não aplicado não é apagado a cada desenho.
pub fn espelhar(app: &Janela, posicao: Option<(f64, f64, f64, f64)>) {
    let ui = app.global::<DecoracaoUi>();
    let ativa = posicao.is_some();
    let (x, y, base, giro) = match posicao {
        Some((x, y, base, giro)) => (
            numero_do_campo(x),
            numero_do_campo(y),
            numero_do_campo(base),
            numero_do_campo(giro),
        ),
        None => Default::default(),
    };
    let atuais = [ui.get_x(), ui.get_y(), ui.get_base(), ui.get_giro()];
    let novos = [x, y, base, giro];
    let mudou = ui.get_ativa() != ativa
        || atuais
            .iter()
            .zip(&novos)
            .any(|(atual, novo)| atual.as_str() != novo.as_str());
    if !mudou {
        return;
    }
    ui.set_ativa(ativa);
    let [x, y, base, giro] = novos;
    ui.set_x(x.into());
    ui.set_y(y.into());
    ui.set_base(base.into());
    ui.set_giro(giro.into());
    ui.set_versao(ui.get_versao().wrapping_add(1));
}

/// O botão Apagar do painel: só o modelo livre selecionado tem (a decoração não se apaga por aqui). O nome e as
/// medidas do modelo livre ficam na bandeja (`sel-titulo` e `sel-campos`); o painel não os repete.
pub fn espelhar_identidade(app: &Janela, resumo: &ResumoSelecao) {
    let ui = app.global::<DecoracaoUi>();
    ui.set_pode_apagar(resumo.tipo == TipoSelecao::ModeloLivre);
    ui.set_pode_editar_livre(resumo.tipo == TipoSelecao::ModeloLivre);
}

fn nome_do_campo(campo: i32) -> &'static str {
    match campo {
        CAMPO_X => "X",
        CAMPO_Y => "Y",
        _ => "altura da base",
    }
}

/// O texto de um campo: milímetros ou graus, sem separador de milhar (`ler_medida` não lê `1.000`),
/// com vírgula e um decimal no máximo.
pub(crate) fn numero_do_campo(valor: f64) -> String {
    let decimos = (valor * 10.0).round() as i64;
    if decimos % 10 == 0 {
        format!("{}", decimos / 10)
    } else {
        format!("{}", decimos as f64 / 10.0).replace('.', ",")
    }
}

/// Um giro em graus digitado (com ou sem o sinal de grau, com vírgula ou ponto).
pub(crate) fn ler_graus(texto: &str) -> Result<f64, String> {
    let limpo = texto.trim().trim_end_matches('°').trim().replace(',', ".");
    limpo
        .parse::<f64>()
        .ok()
        .filter(|g| g.is_finite())
        .ok_or_else(|| format!("giro: \"{}\" não é um número de graus", texto.trim()))
}

/// Aciona "Pôr luminária aqui" (B14) para a decoração atualmente selecionada.
pub fn por_luminaria_selecionada(s: &mut Sessao) -> Result<(), String> {
    let id = decoracao_unica(s).ok_or(SEM_DECORACAO)?;
    s.por_luminaria_do_bloco(id)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Espelha os avisos de quarentena e o botão "Pôr luminária aqui" (B14) da decoração selecionada.
pub fn espelhar_quarentena_e_b14(app: &Janela, s: &Sessao) {
    let ui = app.global::<DecoracaoUi>();
    let id = decoracao_unica(s);
    let aviso = id
        .and_then(|d| s.texto_bloco_isolado(d))
        .unwrap_or_default();
    let tem_b14 = id.is_some_and(|d| s.bloco_tem_luminaria_b14(d));
    ui.set_aviso_quarentena(aviso.into());
    ui.set_tem_luminaria_b14(tem_b14);
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Prova de fonte: o painel não se lê sem a janela. Cada botão do grupo chama o método da sessão e redesenha.
    #[test]
    fn os_dois_botoes_do_grupo_chamam_a_sessao() {
        let codigo = include_str!("decoracao_ui.rs");
        let callback = |gancho: &str| -> &str {
            let inicio = codigo
                .find(gancho)
                .unwrap_or_else(|| panic!("{gancho} não existe"));
            let resto = &codigo[inicio..];
            &resto[..resto.find("});").expect("o fim do callback")]
        };
        let pares = [
            (
                "ui.on_agrupar(",
                "e.projeto.sessao.agrupar_escolhidos_livres();",
            ),
            (
                "ui.on_desagrupar(",
                "e.projeto.sessao.desagrupar_escolhidos_livres();",
            ),
        ];
        for (gancho, chamada) in pares {
            let corpo = callback(gancho);
            assert!(
                corpo.contains(chamada),
                "{gancho} não chama a sessão: {corpo}"
            );
            assert!(
                corpo.contains("crate::redesenhar(app, e);"),
                "{gancho} não redesenha: {corpo}"
            );
        }
    }

    /// Prova de fonte (G4b): Abrir e Fechar o grupo chamam a sessão e redesenham, como os botões de grupo.
    #[test]
    fn abrir_e_fechar_o_grupo_chamam_a_sessao() {
        let codigo = include_str!("decoracao_ui.rs");
        let callback = |gancho: &str| -> &str {
            let inicio = codigo
                .find(gancho)
                .unwrap_or_else(|| panic!("{gancho} não existe"));
            let resto = &codigo[inicio..];
            &resto[..resto.find("});").expect("o fim do callback")]
        };
        let pares = [
            (
                "ui.on_abrir_grupo(",
                "e.projeto.sessao.abrir_grupo_escolhido();",
            ),
            ("ui.on_fechar_grupo(", "e.projeto.sessao.fechar_grupo();"),
        ];
        for (gancho, chamada) in pares {
            let corpo = callback(gancho);
            assert!(
                corpo.contains(chamada),
                "{gancho} não chama a sessão: {corpo}"
            );
            assert!(
                corpo.contains("crate::redesenhar(app, e);"),
                "{gancho} não redesenha: {corpo}"
            );
        }
    }

    /// Prova de fonte (P9b): o clique da lista do Pintar chama a sessão e redesenha, como os botões de grupo.
    #[test]
    fn escolher_material_chama_a_sessao_e_redesenha() {
        let codigo = include_str!("decoracao_ui.rs");
        let inicio = codigo
            .find("ui.on_escolher_material(")
            .expect("on_escolher_material existe");
        let resto = &codigo[inicio..];
        let corpo = &resto[..resto.find("});").expect("o fim do callback")];
        assert!(
            corpo.contains("escolher_material_do_balde(&mut e.projeto.sessao, indice);"),
            "não chama a sessão: {corpo}"
        );
        assert!(
            corpo.contains("crate::redesenhar(app, e);"),
            "não redesenha: {corpo}"
        );
    }

    /// O clique da lista do Pintar: 0 é "Sem material", `i` é o material `i - 1` da lista por nome; fora da faixa e
    /// negativo não mudam o balde.
    #[test]
    fn clique_na_lista_do_pintar_escolhe_no_balde() {
        let mut s = crate::edicao_livre_ui::testes::sessao_com_dois_materiais();
        escolher_material_do_balde(&mut s, 1);
        assert_eq!(
            s.balde(),
            Balde::Material(s.materiais_para_pintar()[0].id),
            "a linha 1 é Tinta A"
        );
        escolher_material_do_balde(&mut s, 0);
        assert_eq!(s.balde(), Balde::SemMaterial, "a linha 0 é Sem material");
        escolher_material_do_balde(&mut s, 3);
        assert_eq!(s.balde(), Balde::SemMaterial, "fora da faixa não muda");
        escolher_material_do_balde(&mut s, -1);
        assert_eq!(s.balde(), Balde::SemMaterial, "negativo não muda");
        escolher_material_do_balde(&mut s, 2);
        assert_eq!(
            s.balde(),
            Balde::Material(s.materiais_para_pintar()[1].id),
            "a linha 2 é Tinta B"
        );
    }

    #[test]
    fn o_texto_do_campo_e_o_que_o_enter_le_de_volta() {
        for v in [0.0, 3000.0, 1500.5, -250.0, 0.04, 89.96] {
            let texto = numero_do_campo(v);
            assert!(!texto.contains('.'), "sem ponto de milhar: {texto}");
            let lido = ler_posicao(&texto).expect("o texto do campo lê de volta");
            assert!((lido - v).abs() < 0.051, "{v} → {texto} → {lido}");
        }
        assert_eq!(numero_do_campo(3000.0), "3000");
        assert_eq!(numero_do_campo(1500.5), "1500,5");
    }

    #[test]
    fn giro_aceita_grau_virgula_e_ponto_e_recusa_o_que_nao_e_numero() {
        assert_eq!(ler_graus("90"), Ok(90.0));
        assert_eq!(ler_graus(" 12,5° "), Ok(12.5));
        assert_eq!(ler_graus("-90"), Ok(-90.0));
        assert!(ler_graus("abc").is_err());
        assert!(ler_graus("").is_err());
        assert!(ler_graus("NaN").is_err());
        assert!(ler_graus("inf").is_err());
    }

    #[test]
    fn painel_move_e_gira_o_modelo_livre_selecionado_cada_um_num_passo_de_desfazer() {
        let mut s = Sessao::nova();
        let id = s.inserir_modelo_livre().expect("inserir");
        aplicar_campo(&mut s, CAMPO_X, "2000").expect("mover em X");
        let (x, _, _, _) = s.posicao_do_alvo(Alvo::ModeloLivre(id)).expect("posição");
        assert!((x - 2000.0).abs() < 0.1, "{x}");
        girar(&mut s, 90.0).expect("girar");
        assert!(s.desfazer().is_some(), "o giro é um passo");
        assert!(s.desfazer().is_some(), "o movimento é outro passo");
        assert!(s.desfazer().is_some(), "a inserção é o último");
        assert!(s.projeto().modelos_livres().obter(id).is_none());
    }

    #[test]
    fn apagar_pelo_painel_e_um_passo_de_desfazer_e_so_vale_para_modelo_livre() {
        let mut s = Sessao::nova();
        let id = s.inserir_modelo_livre().expect("inserir");
        apagar_modelo_livre_selecionado(&mut s).expect("apagar o modelo livre selecionado");
        assert!(s.projeto().modelos_livres().obter(id).is_none());
        assert!(s.desfazer().is_some(), "o apagar é um passo");
        assert!(
            s.projeto().modelos_livres().obter(id).is_some(),
            "volta com o desfazer"
        );

        // Depois de apagar a seleção não tem o modelo livre: o botão recusa e nada muda.
        assert!(s.selecao().e_vazia());
        assert!(apagar_modelo_livre_selecionado(&mut s).is_err());
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn delete_na_vista_3d_apaga_so_o_modelo_livre_selecionado() {
        let mut s = Sessao::nova();
        let id = s.inserir_modelo_livre().expect("inserir");
        assert_eq!(apagar_pela_tecla(&mut s), Some(Ok(())));
        assert!(s.projeto().modelos_livres().obter(id).is_none());
        // Sem modelo livre selecionado, a tecla não faz nada (e não dá mensagem).
        assert_eq!(apagar_pela_tecla(&mut s), None);
        // Somente leitura: a recusa sai como mensagem e nada muda.
        let outro = s.inserir_modelo_livre().expect("inserir");
        s.definir_somente_leitura(true);
        assert!(matches!(apagar_pela_tecla(&mut s), Some(Err(_))));
        assert!(s.projeto().modelos_livres().obter(outro).is_some());
    }

    /// A lista de corte (`fabricacao`) e o quantitativo (`quantitativos`) do projeto de exemplo são os mesmos antes e
    /// depois de inserir o modelo livre: ele não entra nas saídas de fabricação nem de quantitativos.
    #[test]
    fn lista_de_corte_e_quantitativo_nao_mudam_com_o_modelo_livre() {
        let mut s = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
        let perfil_fabricacao = fabricacao::perfis_de_fabrica()
            .into_iter()
            .next()
            .expect("um perfil de fábrica");
        let perfil_quantitativo = quantitativos::perfil::perfis_de_fabrica()
            .into_iter()
            .next()
            .expect("um perfil de quantitativos");
        let pecas_antes = fabricacao::pecas_do_projeto(s.projeto(), &perfil_fabricacao);
        let ferragens_antes = fabricacao::ferragens_do_projeto(s.projeto(), &perfil_fabricacao);
        let quantitativo_antes =
            quantitativos::exportar::exportar(s.projeto(), &perfil_quantitativo)
                .expect("quantitativo");
        assert!(!pecas_antes.is_empty(), "o exemplo tem peças para a lista");

        s.inserir_modelo_livre().expect("inserir");
        assert_eq!(
            pecas_antes,
            fabricacao::pecas_do_projeto(s.projeto(), &perfil_fabricacao)
        );
        assert_eq!(
            ferragens_antes,
            fabricacao::ferragens_do_projeto(s.projeto(), &perfil_fabricacao)
        );
        assert_eq!(
            quantitativo_antes,
            quantitativos::exportar::exportar(s.projeto(), &perfil_quantitativo)
                .expect("quantitativo")
        );
    }

    #[test]
    fn sem_decoracao_selecionada_o_painel_recusa_sem_mudar_nada() {
        let mut s = Sessao::nova();
        let erro = aplicar_campo(&mut s, CAMPO_X, "10").expect_err("nada selecionado");
        assert!(erro.contains("Selecione uma decoração"), "{erro}");
        assert!(girar(&mut s, 90.0).is_err());
        assert!(!s.tem_registros_pendentes());
    }
}
