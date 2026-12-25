//! As opções de DXF e furação do perfil: o que cada uma muda no arquivo, e a prova de que a escolha
//! na tela chega a ele.

use fabricacao::perfil::{
    Canto, ConfigUsinagem, FerramentaRasgo, LadoDaPeca, MomentoDaUsinagem, OrigemPeca, Perfil,
    UnidadeDxf, Variaveis, VersaoDxf, renderizar_camada_para, validar_modelo_de_camada,
    variaveis_da_camada,
};
use modelo::{Face, Medida};
use slint::SharedString;

use crate::exportacao_ui::{
    CAMADAS, canto_do_indice, eixo_do_indice, momento_do_indice, unidade_do_indice,
    usinagem_da_edicao, versao_dxf_do_indice,
};
use crate::{EdicaoPerfil, NotasDoDxf};

const SO_CHAPA: &str =
    "Só vale no DXF por peça, que está desligado: o DXF por chapa não usa esta origem.";
const SOMA_CHAPA: &str = " O DXF por chapa não usa esta origem.";
const SOMA_ESPELHO: &str = " A figura sai espelhada: só serve à máquina que mede a partir desse canto e com o X nesse mesmo lado (aviso FB018).";

/// O texto ao lado de cada opção do DXF: o que a escolha da edição muda no arquivo. `base` é o
/// perfil salvo: só o alívio de canto não está na tela, e vem dele (rasgo, furo de borda, faces e
/// virada estão na tela e a nota usa o que a edição escolheu). As notas de cada modelo de camada e
/// o aviso das camadas vêm no fim.
pub fn notas_do_dxf(base: &Perfil, e: &EdicaoPerfil) -> NotasDoDxf {
    let u = &usinagem_da_edicao(&base.usinagem, e);
    let so_chapa = !e.dxf && e.chapas;
    let origem = OrigemPeca {
        canto: canto_do_indice(e.canto),
        eixo_x: eixo_do_indice(e.eixo_x),
    };
    let canto = if so_chapa {
        SO_CHAPA.to_owned()
    } else {
        let (a, b) = bordas_do_zero(origem.canto, u.virar_em_torno_de);
        let mut t = format!("Na face principal, o zero fica no canto das bordas {a}.");
        // Sem o verso que sai, a frase do arquivo do verso não se aplica.
        if verso_conta(u, so_chapa) {
            t.push_str(&format!(
                " No arquivo do verso, com a peça virada, ele fica no canto das bordas {b}."
            ));
        }
        // O aviso FB018 só existe com o DXF por peça: sem ele, a figura espelhada não sai.
        let espelha = e.dxf && origem.espelha_a_figura();
        if espelha {
            t.push_str(SOMA_ESPELHO);
        }
        if e.chapas {
            t.push_str(SOMA_CHAPA);
        }
        t
    };
    let eixo_x = if so_chapa {
        SO_CHAPA.to_owned()
    } else {
        let mut t = match origem.eixo_x {
            LadoDaPeca::Comprimento => "X é o comprimento da peça e Y, a largura.",
            LadoDaPeca::Largura => "X é a largura da peça e Y, o comprimento.",
        }
        .to_owned();
        // O eixo também espelha a figura: a mesma condição do canto.
        if e.dxf && origem.espelha_a_figura() {
            t.push_str(SOMA_ESPELHO);
        }
        if e.chapas {
            t.push_str(SOMA_CHAPA);
        }
        t
    };
    let versao = versao_dxf_do_indice(e.versao_dxf);
    let camada = |campo: &str| -> SharedString { nota_da_camada(campo, e, u, versao).into() };
    NotasDoDxf {
        desligado: nota_desligado(e).into(),
        versao: nota_da_versao(e.versao_dxf).into(),
        unidade: nota_da_unidade(e.unidade).into(),
        canto: canto.into(),
        eixo_x: eixo_x.into(),
        momento: nota_do_momento(e.momento, so_chapa).into(),
        cam_furo_face: camada("furo_face"),
        cam_furo_escareado: camada("furo_escareado"),
        cam_furo_borda: camada("furo_borda"),
        cam_rasgo: camada("rasgo"),
        cam_rebaixo: camada("rebaixo"),
        cam_recorte: camada("recorte"),
        cam_contorno: camada("contorno"),
        aviso_camadas: aviso_das_camadas(u, e).into(),
        rasgo_com: nota_do_rasgo(u).into(),
        faces: nota_das_faces(u).into(),
        furo_de_borda: nota_do_furo_de_borda(e, u).into(),
        virar: nota_da_virada(e, u).into(),
    }
}

/// Sem DXF (nem por peça nem por chapa), nenhum DXF sai. Etiquetas e G-code ainda usam brocas e
/// profundidade, então a nota diz isso quando eles estão ligados.
fn nota_desligado(e: &EdicaoPerfil) -> String {
    if e.dxf || e.chapas {
        return String::new();
    }
    let mut t = "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil.".to_owned();
    if e.etiquetas || e.gcode {
        t.push_str(
            " Brocas e profundidade máxima ainda valem na conferência das etiquetas e do G-code.",
        );
    }
    t
}

fn nota_da_versao(i: i32) -> String {
    match versao_dxf_do_indice(i) {
        VersaoDxf::R12 => "O DXF de fabricação sai em R12 (AC1009), o único formato que esta exportação grava.".to_owned(),
        VersaoDxf::R2000 => "Esta exportação ainda não grava R2000: com o DXF ligado, este perfil não se salva. Use R12: aí o nome das camadas passa pela regra do R12 (só maiúsculas, sem espaço nem acento, até 31 caracteres).".to_owned(),
    }
}

fn nota_da_unidade(i: i32) -> String {
    match unidade_do_indice(i) {
        UnidadeDxf::Milimetro => "Coordenadas em milímetros: 100 mm sai 100.0. A máquina precisa abrir na mesma unidade.".to_owned(),
        UnidadeDxf::Centimetro => "Coordenadas em centímetros: 100 mm sai 10.0. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade.".to_owned(),
        UnidadeDxf::Polegada => "Coordenadas em polegadas: 100 mm sai 3.93701. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade.".to_owned(),
    }
}

/// `so_chapa`: só o DXF por chapa sai. Ele não leva o furo de borda, então a nota não fala da
/// profundidade dele.
fn nota_do_momento(i: i32, so_chapa: bool) -> String {
    match momento_do_indice(i) {
        MomentoDaUsinagem::AntesDaFita => {
            let posicoes = if so_chapa {
                "e as posições acompanham."
            } else {
                "e as posições e a profundidade do furo de borda acompanham."
            };
            format!(
                "O contorno sai na medida de corte, {posicoes} Só desconta a fita que o padrão do móvel ou este perfil manda descontar: a mais fina que o limite não entra na conta."
            )
        }
        MomentoDaUsinagem::DepoisDaFita => "O contorno sai na medida final, com a fita: posições e profundidades como no projeto. Não vale em perfil com arranjo livre, mesmo com o DXF por chapa e o G-code desligados.".to_owned(),
    }
}

/// O rasgo de fresa ou de serra: o que a ferramenta escolhida faz no arquivo.
fn nota_do_rasgo(u: &ConfigUsinagem) -> String {
    match u.rasgo {
        FerramentaRasgo::Fresa => "O rasgo sai como um retângulo com a largura dele.".to_owned(),
        FerramentaRasgo::Serra => "O rasgo sai como uma linha no meio dele: a largura só vai no nome da camada. Não vale com o DXF por chapa nem com o G-code.".to_owned(),
    }
}

/// O verso conta no DXF da edição: marcado, e não só o DXF por chapa (que não leva o verso).
fn verso_conta(u: &ConfigUsinagem, so_chapa: bool) -> bool {
    !so_chapa && u.faces_usinadas.contains(&Face::Verso)
}

/// As faces que saem, pelas marcadas. Nenhuma marcada: o DXF sai só com o contorno da peça.
fn nota_das_faces(u: &ConfigUsinagem) -> String {
    if Face::TODAS.iter().all(|f| !u.faces_usinadas.contains(f)) {
        return "Nenhuma face marcada: o DXF sai só com o contorno da peça.".to_owned();
    }
    let mut t = "Furo, rasgo e rebaixo em face desmarcada ficam fora do DXF e do G-code: viram operação de bancada, com aviso na conferência (FB006).".to_owned();
    if !u.faces_usinadas.contains(&Face::Principal) {
        t.push_str(" Sem a face principal, o recorte também não sai (FB013), e o DXF por chapa e o G-code não valem.");
    }
    if !u.faces_usinadas.contains(&Face::Verso) {
        t.push_str(" Sem o verso, o arquivo do verso não sai.");
    }
    t
}

/// O furo de borda: sem borda marcada, ligá-lo não tira furo nenhum, e a nota diz o que falta.
fn nota_do_furo_de_borda(e: &EdicaoPerfil, u: &ConfigUsinagem) -> String {
    if !e.furo_de_borda {
        "O furo de borda fica fora do DXF: vira operação de bancada, com aviso na conferência (FB006).".to_owned()
    } else if !u.faces_usinadas.iter().any(|f| f.borda().is_some()) {
        "Falta marcar em \"Bordas usinadas\" a borda que a máquina fura: sem ela, nenhum furo de borda sai.".to_owned()
    } else {
        "O furo de borda sai no DXF por peça, nas bordas marcadas. O DXF por chapa e o G-code não o levam.".to_owned()
    }
}

/// A virada do verso. Sem o verso marcado, ou só com o DXF por chapa, ela não vale, e a nota diz.
fn nota_da_virada(e: &EdicaoPerfil, u: &ConfigUsinagem) -> String {
    if !u.faces_usinadas.contains(&Face::Verso) {
        "Só vale para o verso, que está desmarcado em \"Faces usinadas\".".to_owned()
    } else if !e.dxf && e.chapas {
        "Só vale no DXF por peça, que está desligado.".to_owned()
    } else {
        match u.virar_em_torno_de {
            LadoDaPeca::Largura => "A peça vira como a página de um livro: no arquivo do verso, a posição no comprimento se conta da outra ponta.".to_owned(),
            LadoDaPeca::Comprimento => "A peça vira em torno do comprimento: no arquivo do verso, a posição na largura se conta da outra ponta.".to_owned(),
        }
    }
}

/// Faz furo de borda quando a máquina o aceita e o perfil usina alguma borda: as mesmas duas
/// condições de `decidir` (em `fabricacao::plano_dxf`). Também usada pela troca que pede a peça de teste.
pub(crate) fn faz_furo_de_borda(u: &ConfigUsinagem) -> bool {
    u.aceita_furo_de_borda && u.faces_usinadas.iter().any(|f| f.borda().is_some())
}

/// O modelo de nome da camada `campo` na edição (os nomes são os de [`CAMADAS`]).
fn modelo_da_camada<'a>(e: &'a EdicaoPerfil, campo: &str) -> &'a str {
    match campo {
        "furo_face" => e.cam_furo_face.as_str(),
        "furo_escareado" => e.cam_furo_escareado.as_str(),
        "furo_borda" => e.cam_furo_borda.as_str(),
        "rasgo" => e.cam_rasgo.as_str(),
        "rebaixo" => e.cam_rebaixo.as_str(),
        "recorte" => e.cam_recorte.as_str(),
        _ => e.cam_contorno.as_str(),
    }
}

/// O nome que a tela mostra para a camada `campo` (ver [`CAMADAS`]).
fn rotulo_da_camada(campo: &str) -> &'static str {
    CAMADAS
        .iter()
        .find(|(c, _)| *c == campo)
        .map(|(_, rotulo)| *rotulo)
        .unwrap_or("")
}

/// A nota de uma camada: o que ela é (com o que a escolha de agora muda), um nome de exemplo
/// quando há, e as variáveis que ela aceita.
fn nota_da_camada(campo: &str, e: &EdicaoPerfil, u: &ConfigUsinagem, versao: VersaoDxf) -> String {
    let mut t = o_que_e_a_camada(campo, e, u);
    let so_chapa = !e.dxf && e.chapas;
    if let Some(exemplo) = exemplo_da_camada(campo, modelo_da_camada(e, campo), versao, u, so_chapa)
    {
        t.push_str(&format!(" Ex.: {exemplo}."));
    }
    let aceitas: Vec<String> = variaveis_da_camada(campo)
        .iter()
        .map(|v| format!("{{{v}}}"))
        .collect();
    t.push_str(&format!(" Aceita {}.", aceitas.join(", ")));
    t
}

/// Fim de frase quando a face principal está desmarcada, e só a chapa sai (o verso não conta nela).
const SEM_PRINCIPAL: &str = " A face principal está desmarcada: a camada não sai.";
/// Fim de frase quando a principal e o verso estão desmarcados, com o DXF por peça.
const SEM_PRINCIPAL_E_VERSO: &str =
    " As faces principal e verso estão desmarcadas: a camada não sai.";

/// As faces principal e verso que saem: `(principal, verso)`. O verso só conta com o DXF por peça
/// (ver `verso_conta`). É a única regra dessas duas faces: a nota da camada e o exemplo usam esta.
fn principal_e_verso(u: &ConfigUsinagem, so_chapa: bool) -> (bool, bool) {
    (
        u.faces_usinadas.contains(&Face::Principal),
        verso_conta(u, so_chapa),
    )
}

/// O que a camada `campo` é, e o que a escolha de agora acrescenta (a camada do furo de borda
/// não sai sem DXF por peça, e o alívio de canto só vale para rasgo de fresa, rebaixo e recorte).
/// Quando nenhuma face da camada sai, a frase diz isso no fim.
fn o_que_e_a_camada(campo: &str, e: &EdicaoPerfil, u: &ConfigUsinagem) -> String {
    let so_chapa = !e.dxf && e.chapas;
    let com_alivio = |texto: &str| {
        if u.alivio_de_canto.is_some() {
            format!(
                "{texto} Com o alívio de canto do perfil, sai também um círculo em cada canto interno que fica dentro da peça."
            )
        } else {
            texto.to_owned()
        }
    };
    let (principal, verso) = principal_e_verso(u, so_chapa);
    let nenhuma = !principal && !verso;
    let sem_face = if so_chapa {
        SEM_PRINCIPAL
    } else {
        SEM_PRINCIPAL_E_VERSO
    };
    match campo {
        // Só as faces que saem entram no texto.
        "furo_face" => match (principal, verso) {
            (true, true) => "Círculo de cada furo das faces principal e verso.".to_owned(),
            (true, false) => "Círculo de cada furo da face principal.".to_owned(),
            (false, true) => "Círculo de cada furo da face do verso.".to_owned(),
            (false, false) => format!("Círculo de cada furo de face.{sem_face}"),
        },
        "furo_escareado" => {
            if nenhuma && !so_chapa && faz_furo_de_borda(u) {
                "Furo escareado de borda, separado dos outros.".to_owned()
            } else if nenhuma {
                format!("Furo escareado de face, separado dos outros.{sem_face}")
            } else if so_chapa {
                "Furo escareado da face principal, separado dos outros.".to_owned()
            } else if faz_furo_de_borda(u) {
                "Furo escareado, de face ou de borda, separado dos outros.".to_owned()
            } else {
                "Furo escareado de face, separado dos outros.".to_owned()
            }
        }
        "furo_borda" => {
            let mut t =
                "Linha do furo de borda, da borda até o fundo, com a altura no Z.".to_owned();
            if so_chapa {
                t.push_str(" O DXF por chapa não leva furo de borda: a camada não sai.");
            } else if !faz_furo_de_borda(u) {
                // Ligado sem borda marcada: falta marcar a borda. Desligado: o perfil não faz.
                if e.furo_de_borda {
                    t.push_str(" Falta marcar a borda em \"Bordas usinadas\": a camada não sai.");
                } else {
                    t.push_str(" Este perfil não faz furo de borda: a camada não sai.");
                }
            }
            t
        }
        "rasgo" => {
            let linha = u.rasgo == FerramentaRasgo::Serra;
            let texto = if linha {
                "Linha do meio do rasgo."
            } else {
                "Retângulo do rasgo."
            };
            if nenhuma {
                format!("{texto}{sem_face}")
            } else if linha {
                texto.to_owned()
            } else {
                com_alivio(texto)
            }
        }
        "rebaixo" => {
            if nenhuma {
                format!("Contorno de cada rebaixo.{sem_face}")
            } else {
                com_alivio("Contorno de cada rebaixo.")
            }
        }
        "recorte" => {
            if principal {
                com_alivio("Contorno de cada recorte, que atravessa a peça.")
            } else {
                format!("Contorno de cada recorte, que atravessa a peça.{SEM_PRINCIPAL}")
            }
        }
        _ => "Contorno da peça.".to_owned(),
    }
}

/// A face do exemplo da camada `campo`: uma que sai, para o nome de exemplo ser o de um furo ou
/// rasgo que a peça tem. Furo de face, escareado e rebaixo: o verso se só ele sai, senão a
/// principal; o escareado de borda (ver `o_que_e_a_camada`), a primeira borda marcada. Furo de
/// borda: a primeira borda marcada, e C1 sem nenhuma. Rasgo: o verso se ele sai, senão a principal.
fn face_do_exemplo(campo: &str, u: &ConfigUsinagem, so_chapa: bool) -> Face {
    let (principal, verso) = principal_e_verso(u, so_chapa);
    let primeira_borda = || {
        Face::TODAS
            .iter()
            .copied()
            .find(|f| f.borda().is_some() && u.faces_usinadas.contains(f))
            .unwrap_or(Face::C1)
    };
    match campo {
        "furo_borda" => primeira_borda(),
        "furo_escareado" if !principal && !verso && !so_chapa && faz_furo_de_borda(u) => {
            primeira_borda()
        }
        "rasgo" if verso => Face::Verso,
        "rasgo" => Face::Principal,
        "furo_face" | "furo_escareado" | "rebaixo" if verso && !principal => Face::Verso,
        _ => Face::Principal,
    }
}

/// Um nome de camada de exemplo, com os valores de uma peça de referência. Não sai quando o
/// modelo não passa na validação desta versão, ou usa uma variável que esta camada não tem.
/// `so_chapa` entra só na escolha da face do exemplo (ver `face_do_exemplo`).
fn exemplo_da_camada(
    campo: &str,
    modelo: &str,
    versao: VersaoDxf,
    u: &ConfigUsinagem,
    so_chapa: bool,
) -> Option<String> {
    validar_modelo_de_camada(modelo, versao).ok()?;
    let aceitas = variaveis_da_camada(campo);
    if nomes_no_modelo(modelo).iter().any(|v| !aceitas.contains(v)) {
        return None;
    }
    let face = Some(face_do_exemplo(campo, u, so_chapa));
    let mm = |n: i32| Some(Medida::de_um(n * 1000));
    let texto = |t: &str| Some(t.to_owned());
    let v = match campo {
        "furo_face" => Variaveis {
            diametro: mm(8),
            profundidade: mm(12),
            face,
            ferramenta: texto("BROCA"),
            passante: Some(false),
            ..Variaveis::default()
        },
        "furo_escareado" => Variaveis {
            diametro: mm(5),
            profundidade: mm(18),
            face,
            ferramenta: texto("BROCA"),
            passante: Some(true),
            ..Variaveis::default()
        },
        "furo_borda" => Variaveis {
            diametro: mm(8),
            profundidade: mm(30),
            face,
            ferramenta: texto("BROCA"),
            passante: Some(false),
            altura: mm(9),
            ..Variaveis::default()
        },
        "rasgo" => Variaveis {
            largura: mm(6),
            profundidade: mm(8),
            face,
            ferramenta: texto(match u.rasgo {
                FerramentaRasgo::Serra => "SERRA",
                FerramentaRasgo::Fresa => "FRESA",
            }),
            ..Variaveis::default()
        },
        "rebaixo" => Variaveis {
            profundidade: mm(5),
            face,
            ferramenta: texto("FRESA"),
            ..Variaveis::default()
        },
        _ => Variaveis {
            profundidade: mm(18),
            face,
            ferramenta: texto("FRESA"),
            passante: Some(true),
            ..Variaveis::default()
        },
    };
    renderizar_camada_para(modelo, &v, versao).ok()
}

/// Os nomes das variáveis `{...}` de um modelo, na ordem. A validação já recusou o modelo
/// malformado, então aqui ele é lido sem conferir de novo.
fn nomes_no_modelo(modelo: &str) -> Vec<&str> {
    modelo
        .split('{')
        .skip(1)
        .filter_map(|resto| resto.split_once('}').map(|(nome, _)| nome))
        .collect()
}

/// O que faz duas camadas repetirem: o nome, o que `{ferramenta}` põe nele e o que `{face}` põe.
type ChaveDaCamada<'a> = (&'a str, &'static str, &'static str);

/// Os avisos das camadas, uma linha por item que vale. Só com DXF (por peça ou por chapa). Não
/// impedem salvar nem exportar: há máquina que tem a profundidade cadastrada nela.
fn aviso_das_camadas(u: &ConfigUsinagem, e: &EdicaoPerfil) -> String {
    if !e.dxf && !e.chapas {
        return String::new();
    }
    let borda_sai = e.dxf && faz_furo_de_borda(u);
    let mut linhas: Vec<String> = Vec::new();

    let sem_profundidade: Vec<&str> = ["furo_face", "furo_escareado", "rasgo", "rebaixo"]
        .into_iter()
        .filter(|c| !modelo_da_camada(e, c).contains("{profundidade}"))
        .map(rotulo_da_camada)
        .collect();
    if !sem_profundidade.is_empty() {
        linhas.push(format!(
            "Sem {{profundidade}} no nome, o arquivo não diz a profundidade de: {}.",
            sem_profundidade.join(", ")
        ));
    }

    if borda_sai {
        let sem_diametro: Vec<&str> = ["furo_escareado", "furo_borda"]
            .into_iter()
            .filter(|c| !modelo_da_camada(e, c).contains("{diametro}"))
            .map(rotulo_da_camada)
            .collect();
        if !sem_diametro.is_empty() {
            linhas.push(format!(
                "Sem {{diametro}} no nome, o arquivo não diz o diâmetro do furo feito na borda: {}.",
                sem_diametro.join(", ")
            ));
        }
    }

    if u.rasgo == FerramentaRasgo::Serra && !modelo_da_camada(e, "rasgo").contains("{largura}") {
        linhas.push(
            "Sem {largura} no nome, o arquivo não diz a largura do rasgo de serra.".to_owned(),
        );
    }

    // Camadas que saem com o mesmo nome agrupadas na ordem da primeira. A chave é o nome mais o que
    // `{ferramenta}` e `{face}` põem nele: duas camadas só se repetem se o nome sai igual nas duas.
    // A de furo de borda só entra se ela sai; nome vazio não conta.
    let escareado = modelo_da_camada(e, "furo_escareado");
    let mut grupos: Vec<(ChaveDaCamada, Vec<&str>)> = Vec::new();
    for (campo, rotulo) in CAMADAS {
        if campo == "furo_borda" && !borda_sai {
            continue;
        }
        let nome = modelo_da_camada(e, campo);
        if nome.is_empty() {
            continue;
        }
        let chave = (
            nome,
            ferramenta_da_camada(campo, nome, u),
            lugar_da_camada(campo, nome, escareado),
        );
        match grupos.iter_mut().find(|(k, _)| *k == chave) {
            Some((_, rotulos)) => rotulos.push(rotulo),
            None => grupos.push((chave, vec![rotulo])),
        }
    }
    let repetidos: Vec<String> = grupos
        .iter()
        .filter(|(_, rotulos)| rotulos.len() > 1)
        .map(|(_, rotulos)| rotulos.join(", "))
        .collect();
    if !repetidos.is_empty() {
        linhas.push(format!(
            "Mesmo nome para {}: pela camada, a máquina não distingue uma operação da outra.",
            repetidos.join("; ")
        ));
    }

    linhas.join("\n")
}

/// O que `{ferramenta}` põe no nome da camada `campo`: vazio se o nome não tem a variável.
fn ferramenta_da_camada(campo: &str, nome: &str, u: &ConfigUsinagem) -> &'static str {
    if !nome.contains("{ferramenta}") {
        return "";
    }
    match campo {
        "furo_face" | "furo_escareado" | "furo_borda" => "BROCA",
        "rasgo" => match u.rasgo {
            FerramentaRasgo::Serra => "SERRA",
            FerramentaRasgo::Fresa => "FRESA",
        },
        _ => "FRESA",
    }
}

/// O que `{face}` põe no nome da camada `campo`: a borda no furo de borda, a face nas outras. Se o
/// furo escareado tem o mesmo nome, ele sai em qualquer face, e então o lugar não separa nada.
fn lugar_da_camada(campo: &str, nome: &str, escareado: &str) -> &'static str {
    if !nome.contains("{face}") || nome == escareado {
        return "";
    }
    if campo == "furo_borda" {
        "borda"
    } else {
        "face"
    }
}

/// As bordas do zero, `(face principal, verso)`, para cada canto. O verso sai com a peça virada
/// (ver `Desenho::saida` em `fabricacao::dxf`): a virada troca a ponta de onde se conta, e o zero
/// cai em outra borda.
fn bordas_do_zero(canto: Canto, virar: LadoDaPeca) -> (&'static str, &'static str) {
    match (canto, virar) {
        (Canto::InferiorEsquerdo, LadoDaPeca::Largura) => ("L1 e C1", "L2 e C1"),
        (Canto::InferiorEsquerdo, LadoDaPeca::Comprimento) => ("L1 e C1", "L1 e C2"),
        (Canto::InferiorDireito, LadoDaPeca::Largura) => ("L2 e C1", "L1 e C1"),
        (Canto::InferiorDireito, LadoDaPeca::Comprimento) => ("L2 e C1", "L2 e C2"),
        (Canto::SuperiorEsquerdo, LadoDaPeca::Largura) => ("L1 e C2", "L2 e C2"),
        (Canto::SuperiorEsquerdo, LadoDaPeca::Comprimento) => ("L1 e C2", "L1 e C1"),
        (Canto::SuperiorDireito, LadoDaPeca::Largura) => ("L2 e C2", "L1 e C2"),
        (Canto::SuperiorDireito, LadoDaPeca::Comprimento) => ("L2 e C2", "L2 e C1"),
    }
}

#[cfg(test)]
mod testes {
    use std::path::{Path, PathBuf};

    use fabricacao::perfil::{
        DescontoFita, FerramentaRasgo, LadoDaPeca, MomentoDaUsinagem, Perfil,
    };
    use fabricacao::perfis_da_empresa::CatalogoDePerfis;
    use fabricacao::verificacao::Nivel;
    use modelo::{
        Ambiente, Borda, Chapa, Face, Fitas, Material, Medida, Movel, Origem, OrigemUsinagem,
        Papel, Ponto2, Projeto, TipoMaterial, Transformacao, Usinagem, Veio,
    };

    use super::notas_do_dxf;
    use crate::exportacao_ui::{TelaDeExportacao, edicao_do_perfil, opcoes_de_sistema};
    use crate::{EdicaoPerfil, NotasDoDxf};

    const DATA: &str = "2026-12-24";

    fn pasta_temp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-dxf-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("pasta de teste");
        p
    }

    fn mm(v: i32) -> Medida {
        Medida::de_um(v * 1000)
    }

    /// Uma chapa "Base", 600 x 400 x 18 mm, com as usinagens e as fitas dadas. `fitas` são a borda e
    /// a espessura da fita (a largura é de 22 mm).
    fn projeto_de_pecas(usinagens: Vec<Usinagem>, fitas: &[(Borda, Medida)]) -> Projeto {
        let mut p = Projeto::novo("Peças");
        p.transacao("peças", |tx| {
            let material = tx.inserir(Material {
                nome: "MDF Branco 18".into(),
                codigo: "MDF-18".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(18),
                    comprimento: mm(2750),
                    largura: mm(1850),
                    tem_veio: false,
                    refilo: mm(10),
                },
                cor: None,
                textura: None,
                aparencia: None,
            });
            let mut fitas_da_chapa = Fitas::default();
            for (i, (borda, espessura)) in fitas.iter().enumerate() {
                let fita = tx.inserir(Material {
                    nome: format!("Fita {i}"),
                    codigo: format!("FITA-{i}"),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Fita {
                        largura: mm(22),
                        espessura: *espessura,
                        combina_com: None,
                    },
                    cor: None,
                    textura: None,
                    aparencia: None,
                });
                fitas_da_chapa.definir(*borda, Some(fita));
            }
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nivel: None,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let movel = tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Armário".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: Some("Base".into()),
                origem: Origem::Manual,
                papel: Papel::Base,
                comprimento: mm(600),
                largura: mm(400),
                espessura: mm(18),
                material,
                veio: Veio::Indiferente,
                fitas: fitas_da_chapa,
                usinagens,
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("projeto de teste");
        p
    }

    /// Furo com centro `(x, y)` da face, em milímetros, não passante e acrescentado à mão.
    fn furo(face: Face, x: i32, y: i32, diametro: i32, profundidade: i32) -> Usinagem {
        Usinagem::Furo {
            face,
            x: mm(x),
            y: mm(y),
            diametro: mm(diametro),
            profundidade: mm(profundidade),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Manual,
        }
    }

    /// A tela com o perfil 1 ("DXF genérico de furos") copiado como "Central", e `mudar` aplicado à
    /// cópia.
    fn tela_com(mudar: impl FnOnce(&mut Perfil)) -> TelaDeExportacao {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(1).expect("perfil 1 de fábrica");
        t.duplicar("Central").expect("duplica");
        let mut p = t.perfil().clone();
        mudar(&mut p);
        t.trocar("Central", p).expect("troca");
        t
    }

    /// Põe a edição na tela, salva e confere. Não dá a ciência dos avisos.
    fn conferir(
        t: &mut TelaDeExportacao,
        editar: impl FnOnce(&mut EdicaoPerfil),
        projeto: &Projeto,
    ) {
        let opcoes = t.opcoes_de_sistema();
        let mut e = edicao_do_perfil(t.perfil(), &opcoes);
        editar(&mut e);
        t.salvar_edicao(&e).expect("salva a edição");
        t.verificar(projeto);
    }

    /// Dá a ciência de tudo que pode ser dada e exporta para `raiz/saida`. Devolve a pasta que saiu.
    fn sair(t: &mut TelaDeExportacao, projeto: &Projeto, raiz: &Path) -> PathBuf {
        t.ciente_todos();
        let (pode, texto) = t.situacao(projeto);
        assert!(pode, "a tela não deixa exportar: {texto}");
        t.exportar(projeto, &raiz.join("saida"), DATA);
        assert!(
            !t.resultado.starts_with("Não foi exportado"),
            "{}",
            t.resultado
        );
        pasta_unica(&raiz.join("saida"))
    }

    /// Edita, confere e exporta pela tela. Devolve a pasta que saiu.
    fn exportar_pela_tela(
        t: &mut TelaDeExportacao,
        editar: impl FnOnce(&mut EdicaoPerfil),
        projeto: &Projeto,
        raiz: &Path,
    ) -> PathBuf {
        conferir(t, editar, projeto);
        sair(t, projeto, raiz)
    }

    fn pasta_unica(saida: &Path) -> PathBuf {
        let pastas: Vec<PathBuf> = std::fs::read_dir(saida)
            .expect("saída")
            .map(|e| e.expect("entrada").path())
            .collect();
        assert_eq!(pastas.len(), 1, "uma pasta só: {pastas:?}");
        pastas[0].clone()
    }

    fn ler(pasta: &Path, arquivo: &str) -> String {
        std::fs::read_to_string(pasta.join(arquivo)).expect("arquivo DXF")
    }

    /// Os DXF de uma pasta, em qualquer subpasta.
    fn arquivos_dxf(pasta: &Path) -> Vec<PathBuf> {
        let mut achados = Vec::new();
        if let Ok(entradas) = std::fs::read_dir(pasta) {
            for e in entradas.flatten() {
                let caminho = e.path();
                if caminho.is_dir() {
                    achados.extend(arquivos_dxf(&caminho));
                } else if caminho.extension().and_then(|x| x.to_str()) == Some("dxf") {
                    achados.push(caminho);
                }
            }
        }
        achados
    }

    /// Os pares de um trecho de DXF, como o arquivo grava: código alinhado à direita em 3 colunas e
    /// fim de linha CRLF.
    fn trecho(pares: &[(u32, &str)]) -> String {
        pares
            .iter()
            .map(|(codigo, valor)| format!("{codigo:>3}\r\n{valor}\r\n"))
            .collect()
    }

    #[test]
    fn origem_unidade_e_camadas_chegam_ao_dxf() {
        let raiz = pasta_temp("origem");
        let p = projeto_de_pecas(
            vec![
                furo(Face::Principal, 100, 50, 8, 12),
                furo(Face::Verso, 200, 150, 5, 10),
            ],
            &[],
        );
        let mut t = tela_com(|_| {});
        conferir(
            &mut t,
            |e| {
                e.canto = 3;
                e.eixo_x = 1;
                e.unidade = 1;
                e.cam_furo_face = "F{diametro}-{profundidade}".into();
                e.cam_contorno = "CORTE".into();
            },
            &p,
        );
        assert!(
            t.linhas().iter().any(|l| l.codigo == "FB018"),
            "falta o FB018: a figura do canto superior direito sai espelhada"
        );
        let pasta = sair(&mut t, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");

        let esperados_no_principal = [
            trecho(&[(9, "$INSUNITS"), (70, "5")]),
            trecho(&[(9, "$EXTMAX"), (10, "40.0"), (20, "60.0"), (30, "0.0")]),
            trecho(&[
                (0, "CIRCLE"),
                (8, "F8-12"),
                (10, "35.0"),
                (20, "50.0"),
                (30, "0.0"),
                (40, "0.4"),
            ]),
            // Os quatro vértices do contorno, nesta ordem e um após o outro.
            trecho(&[
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "40.0"),
                (20, "60.0"),
                (30, "0.0"),
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "40.0"),
                (20, "0.0"),
                (30, "0.0"),
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "0.0"),
                (20, "0.0"),
                (30, "0.0"),
                (0, "VERTEX"),
                (8, "CORTE"),
                (10, "0.0"),
                (20, "60.0"),
                (30, "0.0"),
            ]),
        ];
        for esperado in &esperados_no_principal {
            assert!(
                principal.contains(esperado),
                "falta no principal:\n{esperado}"
            );
        }
        for proibido in ["FURO_D8_P12", "CONTORNO", "F5-10"] {
            assert!(!principal.contains(proibido), "não devia ter {proibido}");
        }

        let esperado_no_verso = trecho(&[
            (0, "CIRCLE"),
            (8, "F5-10"),
            (10, "25.0"),
            (20, "20.0"),
            (30, "0.0"),
            (40, "0.25"),
        ]);
        assert!(
            verso.contains(&esperado_no_verso),
            "falta no verso:\n{esperado_no_verso}"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn polegada_sai_convertida() {
        let raiz = pasta_temp("polegada");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(&mut t, |e| e.unidade = 2, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        assert!(
            principal.contains(&trecho(&[
                (0, "CIRCLE"),
                (8, "FURO_D8_P12"),
                (10, "3.93701"),
                (20, "1.9685"),
                (30, "0.0"),
                (40, "0.15748"),
            ])),
            "{principal}"
        );
        assert!(principal.contains(&trecho(&[(9, "$INSUNITS"), (70, "1")])));
        assert!(
            !t.linhas().iter().any(|l| l.codigo == "FB018"),
            "o canto inferior esquerdo não espelha a figura"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn antes_e_depois_da_fita_mudam_as_medidas() {
        // (momento, $EXTMAX em X e Y, furo de face em X e Y, camada do furo de borda, X e Z da linha)
        let casos = [
            (0, "598.0", "399.0", "98.0", "49.0", "11", "248.0"),
            (1, "600.0", "400.0", "100.0", "50.0", "12", "250.0"),
        ];
        for (momento, extmax_x, extmax_y, cx, cy, prof_borda, x_borda) in casos {
            let raiz = pasta_temp(&format!("fita-{momento}"));
            let p = projeto_de_pecas(
                vec![
                    furo(Face::Principal, 100, 50, 8, 12),
                    furo(Face::C1, 250, 9, 8, 12),
                ],
                &[(Borda::L1, mm(2)), (Borda::C1, mm(1))],
            );
            let mut t = tela_com(|p| {
                p.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(Medida::de_decimos(4));
                p.usinagem.faces_usinadas = Face::TODAS.to_vec();
                p.usinagem.aceita_furo_de_borda = true;
            });
            let pasta = exportar_pela_tela(&mut t, |e| e.momento = momento, &p, &raiz);
            let principal = ler(&pasta, "dxf/A-01-01.dxf");
            assert!(
                principal.contains(&trecho(&[(9, "$EXTMAX"), (10, extmax_x), (20, extmax_y),])),
                "momento {momento}:\n{principal}"
            );
            let camada = format!("FURO_BORDA_D8_P{prof_borda}");
            let fim_da_linha = format!("{prof_borda}.0");
            assert!(
                principal.contains(&trecho(&[
                    (0, "CIRCLE"),
                    (8, "FURO_D8_P12"),
                    (10, cx),
                    (20, cy),
                    (30, "0.0"),
                ])),
                "momento {momento}:\n{principal}"
            );
            assert!(
                principal.contains(&trecho(&[
                    (0, "LINE"),
                    (8, camada.as_str()),
                    (10, x_borda),
                    (20, "0.0"),
                    (30, "9.0"),
                    (11, x_borda),
                    (21, fim_da_linha.as_str()),
                    (31, "9.0"),
                ])),
                "momento {momento}:\n{principal}"
            );
            let _ = std::fs::remove_dir_all(&raiz);
        }
    }

    #[test]
    fn fita_fina_nao_desconta_e_a_medida_fica() {
        // Fita de 0,45 mm: o padrão da empresa só desconta a partir de 1 mm.
        let raiz = pasta_temp("fita-fina");
        let p = projeto_de_pecas(
            vec![furo(Face::Principal, 100, 50, 8, 12)],
            &[
                (Borda::L1, Medida::de_um(450)),
                (Borda::C1, Medida::de_um(450)),
            ],
        );
        let mut t = tela_com(|_| {});
        // O perfil salvo está em AntesDaFita: é nele que a fita fina é conferida.
        assert_eq!(t.perfil().usinagem.momento, MomentoDaUsinagem::AntesDaFita);
        let pasta = exportar_pela_tela(&mut t, |_| {}, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        assert!(
            principal.contains(&trecho(&[(9, "$EXTMAX"), (10, "600.0"), (20, "400.0")])),
            "{principal}"
        );
        assert!(principal.contains(&trecho(&[
            (0, "CIRCLE"),
            (8, "FURO_D8_P12"),
            (10, "100.0"),
            (20, "50.0"),
        ])));
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn brocas_fora_da_lista_travam_e_nada_sai() {
        let raiz = pasta_temp("broca");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        conferir(&mut t, |e| e.brocas = "5".into(), &p);
        assert!(
            t.linhas()
                .iter()
                .any(|l| l.codigo == "FB004" && l.nivel == Nivel::Erro),
            "falta o FB004 de erro"
        );
        t.ciente_todos();
        assert!(!t.situacao(&p).0, "com FB004 não pode sair");
        t.exportar(&p, &raiz.join("saida"), DATA);
        assert!(arquivos_dxf(&raiz).is_empty(), "saiu DXF com FB004");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn profundidade_acima_do_limite_trava_e_nada_sai() {
        let raiz = pasta_temp("profundidade");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        conferir(&mut t, |e| e.profundidade = "10".into(), &p);
        assert!(
            t.linhas()
                .iter()
                .any(|l| l.codigo == "FB005" && l.nivel == Nivel::Erro),
            "falta o FB005 de erro"
        );
        t.ciente_todos();
        assert!(!t.situacao(&p).0, "com FB005 não pode sair");
        t.exportar(&p, &raiz.join("saida"), DATA);
        assert!(arquivos_dxf(&raiz).is_empty(), "saiu DXF com FB005");
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn brocas_e_profundidade_no_limite_nao_mudam_o_desenho() {
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let base_raiz = pasta_temp("sem-trava");
        let base = exportar_pela_tela(&mut tela_com(|_| {}), |_| {}, &p, &base_raiz);
        let limite_raiz = pasta_temp("no-limite");
        let no_limite = exportar_pela_tela(
            &mut tela_com(|_| {}),
            |e| {
                e.brocas = "8".into();
                e.profundidade = "12".into();
            },
            &p,
            &limite_raiz,
        );
        let do_base = std::fs::read(base.join("dxf/A-01-01.dxf")).expect("base");
        let do_limite = std::fs::read(no_limite.join("dxf/A-01-01.dxf")).expect("no limite");
        assert_eq!(do_base, do_limite, "o arquivo mudou com a trava no limite");
        let _ = std::fs::remove_dir_all(&base_raiz);
        let _ = std::fs::remove_dir_all(&limite_raiz);
    }

    /// As notas da edição de `t`, sobre o perfil que `t` tem escolhido.
    fn notas_de(t: &TelaDeExportacao, mudar: impl FnOnce(&mut EdicaoPerfil)) -> NotasDoDxf {
        let base = t.perfil();
        let mut e = edicao_do_perfil(base, &t.opcoes_de_sistema());
        mudar(&mut e);
        notas_do_dxf(base, &e)
    }

    /// A tela com o perfil de fábrica `indice` escolhido, sem cópia.
    fn tela_de_fabrica(indice: usize) -> TelaDeExportacao {
        let mut t = TelaDeExportacao::nova(CatalogoDePerfis::novo(), None);
        t.escolher(indice).expect("perfil de fábrica");
        t
    }

    const ESPELHO: &str = " A figura sai espelhada: só serve à máquina que mede a partir desse canto e com o X nesse mesmo lado (aviso FB018).";
    const SUFIXO_CHAPA: &str = " O DXF por chapa não usa esta origem.";
    const SO_CHAPA: &str =
        "Só vale no DXF por peça, que está desligado: o DXF por chapa não usa esta origem.";

    fn zero(a: &str, b: &str) -> String {
        format!(
            "Na face principal, o zero fica no canto das bordas {a}. No arquivo do verso, com a peça virada, ele fica no canto das bordas {b}."
        )
    }

    #[test]
    fn notas_do_dxf_dizem_o_que_muda_no_arquivo() {
        let t = tela_com(|_| {});

        // Sem DXF: a saída desligada; com etiquetas ou G-code, a soma sobre brocas e profundidade.
        assert_eq!(
            notas_de(&t, |e| e.dxf = false).desligado.as_str(),
            "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil."
        );
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.etiquetas = true;
            })
            .desligado
            .as_str(),
            "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil. Brocas e profundidade máxima ainda valem na conferência das etiquetas e do G-code."
        );
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.gcode = true;
            })
            .desligado
            .as_str(),
            "As saídas \"DXF\" e \"DXF por chapa\" estão desligadas na aba Geral: nenhum DXF sai neste perfil. Brocas e profundidade máxima ainda valem na conferência das etiquetas e do G-code."
        );
        assert!(notas_de(&t, |_| {}).desligado.is_empty());

        // Versão.
        assert_eq!(
            notas_de(&t, |e| e.versao_dxf = 0).versao.as_str(),
            "O DXF de fabricação sai em R12 (AC1009), o único formato que esta exportação grava."
        );
        assert_eq!(
            notas_de(&t, |e| e.versao_dxf = 1).versao.as_str(),
            "Esta exportação ainda não grava R2000: com o DXF ligado, este perfil não se salva. Use R12: aí o nome das camadas passa pela regra do R12 (só maiúsculas, sem espaço nem acento, até 31 caracteres)."
        );

        // Unidade.
        assert_eq!(
            notas_de(&t, |e| e.unidade = 0).unidade.as_str(),
            "Coordenadas em milímetros: 100 mm sai 100.0. A máquina precisa abrir na mesma unidade."
        );
        assert_eq!(
            notas_de(&t, |e| e.unidade = 1).unidade.as_str(),
            "Coordenadas em centímetros: 100 mm sai 10.0. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade."
        );
        assert_eq!(
            notas_de(&t, |e| e.unidade = 2).unidade.as_str(),
            "Coordenadas em polegadas: 100 mm sai 3.93701. No nome das camadas, os números continuam em milímetros. A máquina precisa abrir na mesma unidade."
        );

        // Momento.
        assert_eq!(
            notas_de(&t, |e| e.momento = 0).momento.as_str(),
            "O contorno sai na medida de corte, e as posições e a profundidade do furo de borda acompanham. Só desconta a fita que o padrão do móvel ou este perfil manda descontar: a mais fina que o limite não entra na conta."
        );
        // Só o DXF por chapa: não há furo de borda, então a nota não fala da profundidade dele.
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.chapas = true;
                e.momento = 0;
            })
            .momento
            .as_str(),
            "O contorno sai na medida de corte, e as posições acompanham. Só desconta a fita que o padrão do móvel ou este perfil manda descontar: a mais fina que o limite não entra na conta."
        );
        assert_eq!(
            notas_de(&t, |e| e.momento = 1).momento.as_str(),
            "O contorno sai na medida final, com a fita: posições e profundidades como no projeto. Não vale em perfil com arranjo livre, mesmo com o DXF por chapa e o G-code desligados."
        );

        // Canto: as oito linhas da tabela, com o texto inteiro, eixo ao longo do comprimento. O
        // espelho só nos cantos 1 e 2 (com o eixo do comprimento).
        let oito = [
            (0, LadoDaPeca::Largura, zero("L1 e C1", "L2 e C1")),
            (0, LadoDaPeca::Comprimento, zero("L1 e C1", "L1 e C2")),
            (
                1,
                LadoDaPeca::Largura,
                format!("{}{ESPELHO}", zero("L2 e C1", "L1 e C1")),
            ),
            (
                1,
                LadoDaPeca::Comprimento,
                format!("{}{ESPELHO}", zero("L2 e C1", "L2 e C2")),
            ),
            (
                2,
                LadoDaPeca::Largura,
                format!("{}{ESPELHO}", zero("L1 e C2", "L2 e C2")),
            ),
            (
                2,
                LadoDaPeca::Comprimento,
                format!("{}{ESPELHO}", zero("L1 e C2", "L1 e C1")),
            ),
            (3, LadoDaPeca::Largura, zero("L2 e C2", "L1 e C2")),
            (3, LadoDaPeca::Comprimento, zero("L2 e C2", "L2 e C1")),
        ];
        for (canto, virar, esperado) in oito {
            let t = tela_com(|p| p.usinagem.virar_em_torno_de = virar);
            let n = notas_de(&t, |e| e.canto = canto);
            assert_eq!(n.canto.as_str(), esperado, "canto {canto}, virar {virar:?}");
        }

        // Com o DXF ligado, a figura espelha só em (canto, eixo) = (1,0), (2,0), (0,1), (3,1).
        let espelha = [(1, 0), (2, 0), (0, 1), (3, 1)];
        for canto in 0..4 {
            for eixo in 0..2 {
                let n = notas_de(&t, |e| {
                    e.canto = canto;
                    e.eixo_x = eixo;
                });
                assert_eq!(
                    n.canto.contains("espelhada"),
                    espelha.contains(&(canto, eixo)),
                    "canto {canto}, eixo {eixo}: {}",
                    n.canto
                );
                // O eixo espelha pelo mesmo critério, e a nota do eixo também diz isso.
                assert_eq!(
                    n.eixo_x.contains("espelhada"),
                    espelha.contains(&(canto, eixo)),
                    "canto {canto}, eixo {eixo}: {}",
                    n.eixo_x
                );
            }
        }
        // Sem o DXF por peça, nenhuma das duas notas diz que a figura espelha.
        let sem_dxf = notas_de(&t, |e| {
            e.dxf = false;
            e.chapas = false;
            e.canto = 1;
        });
        assert!(!sem_dxf.canto.contains("espelhada"), "{}", sem_dxf.canto);
        assert!(!sem_dxf.eixo_x.contains("espelhada"), "{}", sem_dxf.eixo_x);

        // Eixo X.
        assert_eq!(
            notas_de(&t, |e| e.eixo_x = 0).eixo_x.as_str(),
            "X é o comprimento da peça e Y, a largura."
        );
        assert_eq!(
            notas_de(&t, |e| e.eixo_x = 1).eixo_x.as_str(),
            format!("X é a largura da peça e Y, o comprimento.{ESPELHO}")
        );
    }

    #[test]
    fn so_a_chapa_e_a_chapa_com_o_dxf_dizem_a_origem_certa() {
        // Perfil 3 ("CNC de exemplo"): só a chapa ligada, canto 1.
        let t = tela_de_fabrica(3);
        let so = notas_de(&t, |e| {
            e.dxf = false;
            e.chapas = true;
            e.canto = 1;
        });
        assert_eq!(so.canto.as_str(), SO_CHAPA);
        assert_eq!(so.eixo_x.as_str(), SO_CHAPA);
        assert!(so.desligado.is_empty(), "{}", so.desligado);
        assert!(!so.canto.contains("espelhada"));

        // Com o DXF e a chapa ligados: as duas notas terminam com a soma da chapa.
        // Canto 1 com o eixo do comprimento espelha a figura: o aviso FB018 vai antes da soma.
        let os_dois = notas_de(&t, |e| {
            e.dxf = true;
            e.chapas = true;
            e.canto = 1;
            e.eixo_x = 0;
        });
        assert_eq!(
            os_dois.canto.as_str(),
            format!("{}{ESPELHO}{SUFIXO_CHAPA}", zero("L2 e C1", "L1 e C1"))
        );
        assert_eq!(
            os_dois.eixo_x.as_str(),
            format!("X é o comprimento da peça e Y, a largura.{ESPELHO}{SUFIXO_CHAPA}")
        );
    }

    #[test]
    fn os_valores_das_notas_sao_os_do_arquivo() {
        // 1. O furo principal (100, 50) nas três unidades: o número da nota é o do arquivo.
        for (unidade, numero) in [(0, "100.0"), (1, "10.0"), (2, "3.93701")] {
            let raiz = pasta_temp(&format!("valor-{unidade}"));
            let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
            let mut t = tela_com(|_| {});
            let nota = notas_de(&t, |e| e.unidade = unidade).unidade;
            let pasta = exportar_pela_tela(&mut t, |e| e.unidade = unidade, &p, &raiz);
            let principal = ler(&pasta, "dxf/A-01-01.dxf");
            assert!(
                principal.contains(&trecho(&[(10, numero)])),
                "unidade {unidade}:\n{principal}"
            );
            assert!(nota.contains(numero), "unidade {unidade}: {nota}");
            let _ = std::fs::remove_dir_all(&raiz);
        }

        // 2. O furo do verso (200, 150) de 5 com 10, tudo de fábrica: contado de L2, e o zero em L2 e C1.
        let raiz = pasta_temp("verso-de-fabrica");
        let p = projeto_de_pecas(vec![furo(Face::Verso, 200, 150, 5, 10)], &[]);
        let mut t = tela_com(|_| {});
        let nota = notas_de(&t, |_| {}).canto;
        let pasta = exportar_pela_tela(&mut t, |_| {}, &p, &raiz);
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");
        assert!(
            verso.contains(&trecho(&[
                (0, "CIRCLE"),
                (8, "FURO_D5_P10"),
                (10, "400.0"),
                (20, "150.0"),
                (30, "0.0"),
                (40, "2.5"),
            ])),
            "{verso}"
        );
        assert!(
            nota.contains("ele fica no canto das bordas L2 e C1"),
            "{nota}"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // 3. O mesmo com a virada em torno do comprimento: contado de C2, e o zero em L1 e C2.
        let raiz = pasta_temp("verso-comprimento");
        let p = projeto_de_pecas(vec![furo(Face::Verso, 200, 150, 5, 10)], &[]);
        let mut t = tela_com(|p| p.usinagem.virar_em_torno_de = LadoDaPeca::Comprimento);
        let nota = notas_de(&t, |_| {}).canto;
        let pasta = exportar_pela_tela(&mut t, |_| {}, &p, &raiz);
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");
        assert!(
            verso.contains(&trecho(&[(10, "200.0"), (20, "250.0")])),
            "{verso}"
        );
        assert!(
            nota.contains("ele fica no canto das bordas L1 e C2"),
            "{nota}"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn notas_das_camadas_dizem_o_que_sai() {
        let t = tela_com(|_| {});
        let n = notas_de(&t, |_| {});
        assert_eq!(
            n.cam_furo_face.as_str(),
            "Círculo de cada furo das faces principal e verso. Ex.: FURO_D8_P12. Aceita {diametro}, {profundidade}, {face}, {ferramenta}, {passante}."
        );
        assert_eq!(
            n.cam_furo_escareado.as_str(),
            "Furo escareado de face, separado dos outros. Ex.: ESCAREADO_D5_P18. Aceita {diametro}, {profundidade}, {face}, {ferramenta}, {passante}."
        );
        assert_eq!(
            n.cam_furo_borda.as_str(),
            "Linha do furo de borda, da borda até o fundo, com a altura no Z. Este perfil não faz furo de borda: a camada não sai. Ex.: FURO_BORDA_D8_P30. Aceita {diametro}, {profundidade}, {face}, {ferramenta}, {passante}, {altura}."
        );
        assert_eq!(
            n.cam_rasgo.as_str(),
            "Retângulo do rasgo. Ex.: RASGO_L6_P8. Aceita {profundidade}, {face}, {largura}, {ferramenta}."
        );
        assert_eq!(
            n.cam_rebaixo.as_str(),
            "Contorno de cada rebaixo. Ex.: REBAIXO_P5. Aceita {profundidade}, {face}, {ferramenta}."
        );
        assert_eq!(
            n.cam_recorte.as_str(),
            "Contorno de cada recorte, que atravessa a peça. Ex.: RECORTE. Aceita {profundidade}, {face}, {ferramenta}, {passante}."
        );
        assert_eq!(
            n.cam_contorno.as_str(),
            "Contorno da peça. Ex.: CONTORNO. Aceita {profundidade}, {face}, {ferramenta}, {passante}."
        );

        // Serra: a linha do meio, e sem a largura no Ex. (o modelo de fábrica não a usa).
        let serra = tela_com(|p| p.usinagem.rasgo = FerramentaRasgo::Serra);
        assert!(
            notas_de(&serra, |_| {})
                .cam_rasgo
                .starts_with("Linha do meio do rasgo. Ex.: RASGO_L6_P8.")
        );

        // Alívio de canto de 3 mm: sai na fresa, no rebaixo e no recorte; não no contorno nem na serra.
        let alivio = tela_com(|p| p.usinagem.alivio_de_canto = Some(Medida::de_um(3000)));
        let n = notas_de(&alivio, |_| {});
        const ALIVIO: &str = " Com o alívio de canto do perfil, sai também um círculo em cada canto interno que fica dentro da peça.";
        assert!(
            n.cam_rasgo
                .starts_with(&format!("Retângulo do rasgo.{ALIVIO} Ex.:")),
            "{}",
            n.cam_rasgo
        );
        assert!(
            n.cam_rebaixo
                .starts_with(&format!("Contorno de cada rebaixo.{ALIVIO} Ex.:"))
        );
        assert!(n.cam_recorte.starts_with(&format!(
            "Contorno de cada recorte, que atravessa a peça.{ALIVIO} Ex.:"
        )));
        assert!(!n.cam_contorno.contains("alívio"), "{}", n.cam_contorno);
        let serra_alivio = tela_com(|p| {
            p.usinagem.alivio_de_canto = Some(Medida::de_um(3000));
            p.usinagem.rasgo = FerramentaRasgo::Serra;
        });
        assert!(!notas_de(&serra_alivio, |_| {}).cam_rasgo.contains("alívio"));

        // Modelo minúsculo: não sai o exemplo, e as variáveis continuam.
        let minusculo = notas_de(&t, |e| e.cam_furo_face = "furo".into());
        assert_eq!(
            minusculo.cam_furo_face.as_str(),
            "Círculo de cada furo das faces principal e verso. Aceita {diametro}, {profundidade}, {face}, {ferramenta}, {passante}."
        );

        // Furo de borda: quatro casos.
        let sem_faces = tela_com(|p| p.usinagem.aceita_furo_de_borda = true);
        let n = notas_de(&sem_faces, |_| {});
        assert!(
            n.cam_furo_borda.contains(
                " Falta marcar a borda em \"Bordas usinadas\": a camada não sai. Ex.: FURO_BORDA_D8_P30."
            ),
            "{}",
            n.cam_furo_borda
        );
        let com_c1 = tela_com(|p| {
            p.usinagem.aceita_furo_de_borda = true;
            p.usinagem.faces_usinadas.push(Face::C1);
        });
        assert_eq!(
            notas_de(&com_c1, |_| {}).cam_furo_borda.as_str(),
            "Linha do furo de borda, da borda até o fundo, com a altura no Z. Ex.: FURO_BORDA_D8_P30. Aceita {diametro}, {profundidade}, {face}, {ferramenta}, {passante}, {altura}."
        );
        let so_chapa_com_c1 = notas_de(&com_c1, |e| {
            e.dxf = false;
            e.chapas = true;
        });
        assert_eq!(
            so_chapa_com_c1.cam_furo_borda.as_str(),
            "Linha do furo de borda, da borda até o fundo, com a altura no Z. O DXF por chapa não leva furo de borda: a camada não sai. Ex.: FURO_BORDA_D8_P30. Aceita {diametro}, {profundidade}, {face}, {ferramenta}, {passante}, {altura}."
        );
    }

    #[test]
    fn aviso_das_camadas() {
        let t = tela_com(|_| {});
        // De fábrica, com o DXF ligado: nenhum aviso.
        assert_eq!(notas_de(&t, |_| {}).aviso_camadas.as_str(), "");

        // Cada item sozinho, com o texto inteiro.
        assert_eq!(
            notas_de(&t, |e| e.cam_rebaixo = "REBAIXO".into())
                .aviso_camadas
                .as_str(),
            "Sem {profundidade} no nome, o arquivo não diz a profundidade de: Rebaixo."
        );
        let com_borda = tela_com(|p| {
            p.usinagem.aceita_furo_de_borda = true;
            p.usinagem.faces_usinadas.push(Face::C1);
        });
        assert_eq!(
            notas_de(&com_borda, |e| e.cam_furo_borda =
                "FURO_BORDA_P{profundidade}".into())
            .aviso_camadas
            .as_str(),
            "Sem {diametro} no nome, o arquivo não diz o diâmetro do furo feito na borda: Furo de borda."
        );
        let serra = tela_com(|p| p.usinagem.rasgo = FerramentaRasgo::Serra);
        assert_eq!(
            notas_de(&serra, |e| e.cam_rasgo = "RASGO_P{profundidade}".into())
                .aviso_camadas
                .as_str(),
            "Sem {largura} no nome, o arquivo não diz a largura do rasgo de serra."
        );
        assert_eq!(
            notas_de(&t, |e| e.cam_recorte = "CONTORNO".into())
                .aviso_camadas
                .as_str(),
            "Mesmo nome para Recorte, Contorno: pela camada, a máquina não distingue uma operação da outra."
        );

        // Furo de face e rasgo sem profundidade: uma linha só com os dois.
        assert_eq!(
            notas_de(&t, |e| {
                e.cam_furo_face = "FURO_D{diametro}".into();
                e.cam_rasgo = "RASGO_L{largura}".into();
            })
            .aviso_camadas
            .as_str(),
            "Sem {profundidade} no nome, o arquivo não diz a profundidade de: Furo de face, Rasgo."
        );

        // Dois grupos de nomes iguais: uma linha só, com os grupos separados por ponto e vírgula.
        assert_eq!(
            notas_de(&t, |e| {
                e.cam_rasgo = "RASGO_L{largura}_P{profundidade}".into();
                e.cam_rebaixo = "RASGO_L{largura}_P{profundidade}".into();
                e.cam_recorte = "CONTORNO".into();
            })
            .aviso_camadas
            .as_str(),
            "Mesmo nome para Rasgo, Rebaixo; Recorte, Contorno: pela camada, a máquina não distingue uma operação da outra."
        );

        // DXF desligado: nenhum aviso, mesmo com nomes iguais.
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.cam_recorte = "CONTORNO".into();
            })
            .aviso_camadas
            .as_str(),
            ""
        );

        // Furo de borda igual ao de face: não sai nas faces de fábrica, então não conta.
        let borda_sem_faces = tela_com(|p| p.usinagem.aceita_furo_de_borda = true);
        assert_eq!(
            notas_de(&borda_sem_faces, |e| {
                e.cam_furo_borda = "FURO_D{diametro}_P{profundidade}".into();
            })
            .aviso_camadas
            .as_str(),
            ""
        );
        assert_eq!(
            notas_de(&borda_sem_faces, |e| {
                e.dxf = false;
                e.chapas = true;
                e.cam_furo_borda = "FURO_D{diametro}_P{profundidade}".into();
            })
            .aviso_camadas
            .as_str(),
            ""
        );
    }

    #[test]
    fn mesmo_nome_so_quando_o_nome_sai_igual() {
        let t = tela_com(|_| {});
        // `{ferramenta}` põe BROCA nos furos e FRESA ou SERRA no rasgo: com fresa, rasgo e rebaixo
        // saem com o mesmo nome; com serra, não.
        let ferramenta = "{ferramenta}_P{profundidade}";
        let n = notas_de(&t, |e| {
            e.cam_furo_face = ferramenta.into();
            e.cam_rasgo = ferramenta.into();
        });
        assert!(
            !n.aviso_camadas.contains("Mesmo nome"),
            "{}",
            n.aviso_camadas
        );
        let n = notas_de(&t, |e| {
            e.cam_rasgo = ferramenta.into();
            e.cam_rebaixo = ferramenta.into();
        });
        assert!(
            n.aviso_camadas.contains(
                "Mesmo nome para Rasgo, Rebaixo: pela camada, a máquina não distingue uma operação da outra."
            ),
            "{}",
            n.aviso_camadas
        );
        let serra = tela_com(|p| p.usinagem.rasgo = FerramentaRasgo::Serra);
        let n = notas_de(&serra, |e| {
            e.cam_rasgo = ferramenta.into();
            e.cam_rebaixo = ferramenta.into();
        });
        assert!(
            !n.aviso_camadas.contains("Mesmo nome"),
            "{}",
            n.aviso_camadas
        );

        // `{face}` põe a borda no furo de borda e a face nas outras: o mesmo nome não repete.
        // O furo escareado, com o mesmo nome, sai em qualquer face: aí repete com os três.
        let com_borda = tela_com(|p| {
            p.usinagem.aceita_furo_de_borda = true;
            p.usinagem.faces_usinadas.push(Face::C1);
        });
        let igual = "FURO_{face}_D{diametro}_P{profundidade}";
        let n = notas_de(&com_borda, |e| {
            e.cam_furo_face = igual.into();
            e.cam_furo_borda = igual.into();
        });
        assert!(
            !n.aviso_camadas.contains("Mesmo nome"),
            "{}",
            n.aviso_camadas
        );
        let n = notas_de(&com_borda, |e| {
            e.cam_furo_face = igual.into();
            e.cam_furo_escareado = igual.into();
            e.cam_furo_borda = igual.into();
        });
        assert!(
            n.aviso_camadas.contains(
                "Mesmo nome para Furo de face, Furo escareado, Furo de borda: pela camada, a máquina não distingue uma operação da outra."
            ),
            "{}",
            n.aviso_camadas
        );

        // Prova que faltava: só com o DXF por chapa, a borda não sai, e o nome dela não entra no aviso.
        let n = notas_de(&com_borda, |e| {
            e.dxf = false;
            e.chapas = true;
            e.cam_furo_face = igual.into();
            e.cam_furo_borda = igual.into();
        });
        assert!(
            !n.aviso_camadas.contains("Mesmo nome"),
            "{}",
            n.aviso_camadas
        );
        let n = notas_de(&com_borda, |e| {
            e.dxf = false;
            e.chapas = true;
            e.cam_furo_borda = "FURO_BORDA_P{profundidade}".into();
        });
        assert!(
            !n.aviso_camadas.contains("Sem {diametro}"),
            "{}",
            n.aviso_camadas
        );

        // Laço: nenhum perfil de fábrica tem aviso de camada.
        for p in fabricacao::perfis_de_fabrica() {
            let sistemas =
                opcoes_de_sistema(&[], p.identificacao.sistema_codigo_externo.as_deref());
            let e = edicao_do_perfil(&p, &sistemas);
            let aviso = notas_do_dxf(&p, &e).aviso_camadas;
            assert!(aviso.is_empty(), "{}: {aviso}", p.identificacao.nome);
        }
    }

    #[test]
    fn notas_seguem_as_faces_usinadas() {
        let t = tela_com(|_| {});
        // Furo de face: só as faces que saem entram no texto.
        let furo = |e: &mut EdicaoPerfil| e.face_verso = false;
        assert!(
            notas_de(&t, furo)
                .cam_furo_face
                .starts_with("Círculo de cada furo da face principal. Ex.:")
        );
        assert!(
            notas_de(&t, |e| e.face_principal = false)
                .cam_furo_face
                .starts_with("Círculo de cada furo da face do verso. Ex.:")
        );
        assert!(
            notas_de(&t, |e| {
                e.face_principal = false;
                e.face_verso = false;
            })
            .cam_furo_face
            .starts_with(
                "Círculo de cada furo de face. As faces principal e verso estão desmarcadas: a camada não sai. Ex.:"
            )
        );
        // Furo escareado: a frase depende de ser só a chapa e de haver furo de borda. O caso "só a
        // chapa" usa o perfil com furo de borda e C1, para o furo de borda estar em jogo.
        let com_borda = tela_com(|p| {
            p.usinagem.aceita_furo_de_borda = true;
            p.usinagem.faces_usinadas.push(Face::C1);
        });
        let so_chapa = notas_de(&com_borda, |e| {
            e.dxf = false;
            e.chapas = true;
        });
        assert!(
            so_chapa
                .cam_furo_escareado
                .starts_with("Furo escareado da face principal, separado dos outros.")
        );
        assert!(
            notas_de(&com_borda, |_| {})
                .cam_furo_escareado
                .starts_with("Furo escareado, de face ou de borda, separado dos outros.")
        );
        assert!(
            notas_de(&t, |_| {})
                .cam_furo_escareado
                .starts_with("Furo escareado de face, separado dos outros.")
        );
        // Sem principal nem verso: é de borda se o furo de borda sai; senão, de face, com a frase.
        assert!(
            notas_de(&com_borda, |e| {
                e.face_principal = false;
                e.face_verso = false;
            })
            .cam_furo_escareado
            .starts_with("Furo escareado de borda, separado dos outros. Ex.: ESCAREADO_D5_P18.")
        );
        assert!(
            notas_de(&t, |e| {
                e.face_principal = false;
                e.face_verso = false;
            })
            .cam_furo_escareado
            .starts_with(
                "Furo escareado de face, separado dos outros. As faces principal e verso estão desmarcadas: a camada não sai. Ex.:"
            )
        );
        // Só a chapa, sem principal: a frase é a da principal.
        assert!(
            notas_de(&com_borda, |e| {
                e.dxf = false;
                e.chapas = true;
                e.face_principal = false;
            })
            .cam_furo_escareado
            .starts_with(
                "Furo escareado de face, separado dos outros. A face principal está desmarcada: a camada não sai. Ex.:"
            )
        );
        // Exemplo do rasgo: é do verso só quando o verso sai.
        let rasgo = "RASGO_{face}_P{profundidade}";
        assert!(
            notas_de(&t, |e| e.cam_rasgo = rasgo.into())
                .cam_rasgo
                .contains("Ex.: RASGO_VERSO_P8.")
        );
        assert!(
            notas_de(&t, |e| {
                e.cam_rasgo = rasgo.into();
                e.face_verso = false;
            })
            .cam_rasgo
            .contains("Ex.: RASGO_PRINCIPAL_P8.")
        );
        assert!(
            notas_de(&t, |e| {
                e.cam_rasgo = rasgo.into();
                e.dxf = false;
                e.chapas = true;
            })
            .cam_rasgo
            .contains("Ex.: RASGO_PRINCIPAL_P8.")
        );
        // Só a chapa, sem principal: o furo de face diz a frase da chapa.
        assert!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.chapas = true;
                e.face_principal = false;
            })
            .cam_furo_face
            .starts_with(
                "Círculo de cada furo de face. A face principal está desmarcada: a camada não sai. Ex.:"
            )
        );
        // Sem principal nem verso, rasgo e rebaixo saem sem a frase do alívio, com a frase de faces.
        let alivio = tela_com(|p| p.usinagem.alivio_de_canto = Some(Medida::de_um(3000)));
        let n = notas_de(&alivio, |e| {
            e.face_principal = false;
            e.face_verso = false;
        });
        assert!(
            n.cam_rasgo.starts_with(
                "Retângulo do rasgo. As faces principal e verso estão desmarcadas: a camada não sai. Ex.:"
            ),
            "{}",
            n.cam_rasgo
        );
        assert!(
            n.cam_rebaixo.starts_with(
                "Contorno de cada rebaixo. As faces principal e verso estão desmarcadas: a camada não sai. Ex.:"
            ),
            "{}",
            n.cam_rebaixo
        );
        assert!(!n.cam_rasgo.contains("alívio"), "{}", n.cam_rasgo);
        assert!(!n.cam_rebaixo.contains("alívio"), "{}", n.cam_rebaixo);
        // Recorte sem a principal: a frase da principal, sem a do alívio.
        let n = notas_de(&alivio, |e| e.face_principal = false);
        assert!(
            n.cam_recorte.starts_with(
                "Contorno de cada recorte, que atravessa a peça. A face principal está desmarcada: a camada não sai. Ex.:"
            ),
            "{}",
            n.cam_recorte
        );
        assert!(!n.cam_recorte.contains("alívio"), "{}", n.cam_recorte);

        // Exemplo: uma face que sai. Só o verso sai, então o furo de face e o rebaixo usam o verso.
        // Sob R2000: no pior caso, `FURO_{face}_D{diametro}_P{profundidade}` tem 32 caracteres e o
        // R12 aceita 31, então o modelo nem chega ao exemplo (ver `validar_modelo_de_camada`).
        let n = notas_de(&t, |e| {
            e.versao_dxf = 1;
            e.cam_furo_face = "FURO_{face}_D{diametro}_P{profundidade}".into();
            e.cam_rebaixo = "REBAIXO_{face}_P{profundidade}".into();
            e.face_principal = false;
        });
        assert!(
            n.cam_furo_face.contains("Ex.: FURO_VERSO_D8_P12."),
            "{}",
            n.cam_furo_face
        );
        assert!(
            n.cam_rebaixo.contains("Ex.: REBAIXO_VERSO_P5."),
            "{}",
            n.cam_rebaixo
        );
        // Furo de borda só com C2 marcada: o exemplo usa a C2, não a C1 de antes.
        let so_c2 = tela_com(|p| {
            p.usinagem.aceita_furo_de_borda = true;
            p.usinagem.faces_usinadas = vec![Face::C2];
        });
        let n = notas_de(&so_c2, |e| {
            e.cam_furo_borda = "B_{face}_D{diametro}_P{profundidade}".into();
        });
        assert!(
            n.cam_furo_borda.contains("Ex.: B_C2_D8_P30."),
            "{}",
            n.cam_furo_borda
        );
        // Escareado de borda, sem principal nem verso: o exemplo usa a primeira borda marcada (C1).
        let n = notas_de(&com_borda, |e| {
            e.cam_furo_escareado = "B_{face}_D{diametro}_P{profundidade}".into();
            e.face_principal = false;
            e.face_verso = false;
        });
        assert!(
            n.cam_furo_escareado.contains("Ex.: B_C1_D5_P18."),
            "{}",
            n.cam_furo_escareado
        );

        // Canto: sem o verso, a frase do arquivo do verso não sai.
        let sem_verso = notas_de(&t, |e| e.face_verso = false).canto;
        assert_eq!(
            sem_verso.as_str(),
            "Na face principal, o zero fica no canto das bordas L1 e C1."
        );
        assert!(!sem_verso.contains("verso"), "{sem_verso}");
    }

    #[test]
    fn notas_da_usinagem_dizem_o_que_muda() {
        const FACES: &str = "Furo, rasgo e rebaixo em face desmarcada ficam fora do DXF e do G-code: viram operação de bancada, com aviso na conferência (FB006).";
        let t = tela_com(|_| {});
        // Rasgo: a nota da ferramenta, e o nome da camada de rasgo com serra.
        assert_eq!(
            notas_de(&t, |_| {}).rasgo_com.as_str(),
            "O rasgo sai como um retângulo com a largura dele."
        );
        let serra = notas_de(&t, |e| e.rasgo_com = 1);
        assert_eq!(
            serra.rasgo_com.as_str(),
            "O rasgo sai como uma linha no meio dele: a largura só vai no nome da camada. Não vale com o DXF por chapa nem com o G-code."
        );
        assert!(serra.cam_rasgo.starts_with("Linha do meio do rasgo."));

        // Faces: de cada caso, o texto inteiro, com as duas somas juntas.
        assert_eq!(notas_de(&t, |_| {}).faces.as_str(), FACES);
        let sem_principal = notas_de(&t, |e| e.face_principal = false);
        assert_eq!(
            sem_principal.faces.as_str(),
            format!("{FACES} Sem a face principal, o recorte também não sai (FB013), e o DXF por chapa e o G-code não valem.").as_str()
        );
        let sem_verso = notas_de(&t, |e| e.face_verso = false);
        assert_eq!(
            sem_verso.faces.as_str(),
            format!("{FACES} Sem o verso, o arquivo do verso não sai.").as_str()
        );
        let sem_as_duas = notas_de(&t, |e| {
            e.face_principal = false;
            e.face_verso = false;
            e.face_c1 = true;
        });
        assert_eq!(
            sem_as_duas.faces.as_str(),
            format!("{FACES} Sem a face principal, o recorte também não sai (FB013), e o DXF por chapa e o G-code não valem. Sem o verso, o arquivo do verso não sai.").as_str()
        );
        // Nenhuma das seis marcada: a nota é só esta frase, sem as somas.
        let nenhuma = notas_de(&t, |e| {
            e.face_principal = false;
            e.face_verso = false;
        });
        assert_eq!(
            nenhuma.faces.as_str(),
            "Nenhuma face marcada: o DXF sai só com o contorno da peça."
        );

        // Furo de borda: desligado, ligado sem borda, e ligado com borda marcada.
        assert_eq!(
            notas_de(&t, |_| {}).furo_de_borda.as_str(),
            "O furo de borda fica fora do DXF: vira operação de bancada, com aviso na conferência (FB006)."
        );
        assert_eq!(
            notas_de(&t, |e| e.furo_de_borda = true)
                .furo_de_borda
                .as_str(),
            "Falta marcar em \"Bordas usinadas\" a borda que a máquina fura: sem ela, nenhum furo de borda sai."
        );
        assert_eq!(
            notas_de(&t, |e| {
                e.furo_de_borda = true;
                e.face_c1 = true;
            })
            .furo_de_borda
            .as_str(),
            "O furo de borda sai no DXF por peça, nas bordas marcadas. O DXF por chapa e o G-code não o levam."
        );

        // Virada: verso desmarcado, só a chapa, e as duas posições.
        assert_eq!(
            notas_de(&t, |e| {
                e.face_verso = false;
                e.virar = 1;
            })
            .virar
            .as_str(),
            "Só vale para o verso, que está desmarcado em \"Faces usinadas\"."
        );
        assert_eq!(
            notas_de(&t, |e| {
                e.dxf = false;
                e.chapas = true;
                e.virar = 1;
            })
            .virar
            .as_str(),
            "Só vale no DXF por peça, que está desligado."
        );
        assert_eq!(
            notas_de(&t, |e| e.virar = 0).virar.as_str(),
            "A peça vira como a página de um livro: no arquivo do verso, a posição no comprimento se conta da outra ponta."
        );
        let em_torno_do_comprimento = notas_de(&t, |e| e.virar = 1);
        assert_eq!(
            em_torno_do_comprimento.virar.as_str(),
            "A peça vira em torno do comprimento: no arquivo do verso, a posição na largura se conta da outra ponta."
        );
        // Com a virada, o canto do verso sai na outra borda (canto 0, virada em torno do comprimento).
        assert!(
            em_torno_do_comprimento
                .canto
                .contains("ele fica no canto das bordas L1 e C2"),
            "{}",
            em_torno_do_comprimento.canto
        );
    }

    #[test]
    fn aviso_da_camada_nao_impede_salvar_nem_exportar() {
        let raiz = pasta_temp("aviso-camada");
        let p = projeto_de_pecas(vec![furo(Face::Principal, 100, 50, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        let mut e = edicao_do_perfil(t.perfil(), &t.opcoes_de_sistema());
        e.cam_recorte = "CONTORNO".into();
        assert!(
            !notas_do_dxf(t.perfil(), &e).aviso_camadas.is_empty(),
            "falta o aviso da camada"
        );
        t.comecar_edicao(e.clone());
        assert_eq!(t.retorno_da_edicao(&e).problema, "");
        let pasta = exportar_pela_tela(&mut t, |e| e.cam_recorte = "CONTORNO".into(), &p, &raiz);
        assert!(pasta.join("dxf/A-01-01.dxf").is_file());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn rasgo_faces_borda_e_virada_chegam_ao_dxf() {
        let rasgo = Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(100), mm(200)),
            ate: Ponto2::novo(mm(500), mm(200)),
            largura: mm(6),
            profundidade: mm(8),
            origem: OrigemUsinagem::Manual,
        };

        // Rasgo de serra: uma linha no meio do rasgo, com a largura só no nome da camada.
        let raiz = pasta_temp("rasgo-serra");
        let p = projeto_de_pecas(vec![rasgo.clone()], &[]);
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(&mut t, |e| e.rasgo_com = 1, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        let linha_do_meio = trecho(&[
            (0, "LINE"),
            (8, "RASGO_L6_P8"),
            (10, "100.0"),
            (20, "200.0"),
            (30, "0.0"),
            (11, "500.0"),
            (21, "200.0"),
            (31, "0.0"),
        ]);
        assert!(
            principal.contains(&linha_do_meio),
            "falta a linha:\n{linha_do_meio}\no arquivo:\n{principal}"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // Rasgo de fresa (o padrão): retângulo de 6 mm, de y 197 a 203, sem linha com a camada.
        let raiz = pasta_temp("rasgo-fresa");
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(&mut t, |e| e.rasgo_com = 0, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        let retangulo = trecho(&[
            (0, "VERTEX"),
            (8, "RASGO_L6_P8"),
            (10, "100.0"),
            (20, "203.0"),
            (30, "0.0"),
            (0, "VERTEX"),
            (8, "RASGO_L6_P8"),
            (10, "500.0"),
            (20, "203.0"),
            (30, "0.0"),
            (0, "VERTEX"),
            (8, "RASGO_L6_P8"),
            (10, "500.0"),
            (20, "197.0"),
            (30, "0.0"),
            (0, "VERTEX"),
            (8, "RASGO_L6_P8"),
            (10, "100.0"),
            (20, "197.0"),
            (30, "0.0"),
        ]);
        assert!(
            principal.contains(&retangulo),
            "falta o retângulo:\n{retangulo}\no arquivo:\n{principal}"
        );
        assert!(
            !principal.contains(&trecho(&[(0, "LINE"), (8, "RASGO_L6_P8")])),
            "o rasgo de fresa não pode ter linha com a camada"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // Furo de borda na face C1: sai na camada de furo de borda, com a face marcada.
        let raiz = pasta_temp("furo-borda");
        let p = projeto_de_pecas(vec![furo(Face::C1, 250, 9, 8, 12)], &[]);
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(
            &mut t,
            |e| {
                e.furo_de_borda = true;
                e.face_c1 = true;
            },
            &p,
            &raiz,
        );
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        let linha_do_furo = trecho(&[
            (0, "LINE"),
            (8, "FURO_BORDA_D8_P12"),
            (10, "250.0"),
            (20, "0.0"),
            (30, "9.0"),
            (11, "250.0"),
            (21, "12.0"),
            (31, "9.0"),
        ]);
        assert!(
            principal.contains(&linha_do_furo),
            "falta o furo de borda:\n{linha_do_furo}\no arquivo:\n{principal}"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // O mesmo furo, com só o furo de borda ligado: a face C1 não está marcada, então o furo
        // vira operação de bancada (FB006) e não sai no DXF.
        let raiz = pasta_temp("furo-borda-sem-face");
        let mut t = tela_com(|_| {});
        conferir(&mut t, |e| e.furo_de_borda = true, &p);
        assert!(
            t.linhas().iter().any(|l| l.codigo == "FB006"),
            "falta o FB006 do furo fora das faces"
        );
        let pasta = sair(&mut t, &p, &raiz);
        let principal = ler(&pasta, "dxf/A-01-01.dxf");
        assert!(
            !principal.contains("FURO_BORDA"),
            "não devia sair furo de borda"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // Virada em torno do comprimento: o furo do verso (200, 150) espelha a largura, 400 - 150 = 250.
        let raiz = pasta_temp("virada");
        let p = projeto_de_pecas(vec![furo(Face::Verso, 200, 150, 5, 10)], &[]);
        let mut t = tela_com(|_| {});
        let pasta = exportar_pela_tela(&mut t, |e| e.virar = 1, &p, &raiz);
        let verso = ler(&pasta, "dxf/A-01-01_verso.dxf");
        let furo_do_verso = trecho(&[
            (0, "CIRCLE"),
            (8, "FURO_D5_P10"),
            (10, "200.0"),
            (20, "250.0"),
            (30, "0.0"),
            (40, "2.5"),
        ]);
        assert!(
            verso.contains(&furo_do_verso),
            "falta o furo do verso virado:\n{furo_do_verso}\no arquivo:\n{verso}"
        );
        let _ = std::fs::remove_dir_all(&raiz);

        // Sem a face do verso marcada, o furo do verso vira bancada: o arquivo do verso não sai.
        let raiz = pasta_temp("virada-sem-verso");
        let mut t = tela_com(|_| {});
        conferir(
            &mut t,
            |e| {
                e.virar = 1;
                e.face_verso = false;
            },
            &p,
        );
        assert!(
            t.linhas().iter().any(|l| l.codigo == "FB006"),
            "falta o FB006 do furo do verso"
        );
        let pasta = sair(&mut t, &p, &raiz);
        assert!(
            !pasta.join("dxf/A-01-01_verso.dxf").exists(),
            "não devia sair o arquivo do verso"
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
