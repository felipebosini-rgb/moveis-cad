//! Máquina de estados das telas do instalador. É pura: não usa Slint nem Windows, e roda nos
//! testes do Linux.
//!
//! A tela desenha o que [`Fluxo`] devolve (títulos, rodapés, botões, painel, etapas, dicas) e
//! encaminha cada clique com [`Fluxo::acionar`]. Quando o clique pede uma operação, `acionar`
//! devolve um [`Comando`] que o `main` executa (na thread de operação, com `transacao`, e
//! com elevação pelo `processo` quando for preciso). O andamento, a conclusão e a falha voltam
//! com [`Fluxo::evento`].
//!
//! Os textos, as etapas por operação, as dicas e os créditos são os do desenho
//! (`Main.dc.html`, script no fim). As etapas "agora" e "feita" saem da fração do andamento
//! (0 a 1), não do texto da etapa que o motor informa.

use std::path::{Path, PathBuf};

use crate::erro::{Codigo, Erro};
use crate::local::{Escopo, MARGEM_DE_ESPACO};
use crate::pacote::{
    COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS,
    COMPONENTE_OBRIGATORIO,
};
use crate::processo::{CODIGO_CONCLUIDO, CODIGO_ERRO, CODIGO_FECHADO_SEM_CONCLUIR};
use crate::transacao::{
    Andamento, PedidoAtualizar, PedidoDesinstalar, PedidoInstalar, PedidoReparar, Relatorio,
    texto_de_componente_mantido,
};

/// Textos fixos da tela (os do desenho que não dependem de estado).
pub const TEXTO_ALTERAR_PASTA: &str = "Alterar…";
pub const NOTA_TODOS_USUARIOS: &str = "Pede permissão de administrador";
pub const NOTA_SO_PARA_MIM: &str = "Não pede administrador";
pub const NOTA_ACERVO_INDISPONIVEL: &str = "não incluído nesta versão";
pub const NOTA_CYCLES_INDISPONIVEL: &str = "não incluído nesta versão";
pub const NOME_EXTRA: &str = "Modelos extras com crédito obrigatório (CC BY 4.0)";
/// O nome da opção do extra quando o pacote não o traz: curto, para não cortar na linha.
pub const NOME_EXTRA_AUSENTE: &str = "Modelos extras (CC BY 4.0)";
/// Aviso da atualização para um componente que o pacote traz e a instalação não tem.
fn texto_de_componente_novo(id: &str) -> &'static str {
    match id {
        COMPONENTE_OBJETOS => {
            "Este instalador traz objetos 3D que você não tem. Para incluí-los, desinstale e instale de novo; seus projetos não são apagados."
        }
        COMPONENTE_EXTRA => {
            "Este instalador traz modelos extras que você não tem. Para incluí-los, desinstale e instale de novo; seus projetos não são apagados."
        }
        COMPONENTE_CYCLES => {
            "Esta versão traz o motor de render final (Cycles), que não está instalado. Para incluí-lo, desinstale e instale de novo com ele marcado; seus projetos não são apagados."
        }
        _ => {
            "Este instalador traz o acervo de materiais que você não tem. Para incluí-lo, desinstale e instale de novo; seus projetos não são apagados."
        }
    }
}

/// A linha que explica o extra na tela Local: o crédito do autor aparece no programa.
pub const AJUDA_EXTRA: &str =
    "O crédito do autor aparece no programa e precisa acompanhar a imagem publicada.";
pub const AJUDA_CYCLES: &str =
    "Para gerar a foto final com qualidade de estúdio. Dá para usar o programa sem ele.";
pub const TEXTO_ABRIR_AGORA: &str = "Abrir o Axiordos Arq agora";
pub const TEXTO_LEMBRETE_MOUSE: &str = "Na primeira abertura, você escolhe como o mouse funciona: do jeito do SketchUp, do Promob ou do AutoCAD. Dá para trocar depois em Configurações.";
pub const TEXTO_APAGAR_CONFIG: &str = "Apagar também minhas configurações";
pub const NOTA_APAGAR_CONFIG: &str = "Esquema de mouse, penas da empresa, perfis de fornecedor e catálogo. Deixe desmarcado se vai reinstalar.";
pub const TEXTO_RODAPE_BOASVINDAS: &str = "Windows 10 ou 11, 64 bits";
pub const TEXTO_RODAPE_CREDITOS: &str = "As licenças vêm na pasta do programa (LICENCAS-DE-TERCEIROS.txt e a LICENCAS de cada acervo instalado)";
/// O rodapé da aba de créditos quando o motor da foto final (`cycles`) está no pacote ou na instalação.
pub const TEXTO_RODAPE_CREDITOS_DA_FOTO_FINAL: &str = "As licenças vêm na pasta do programa (LICENCAS-DE-TERCEIROS.txt e a LICENCAS de cada acervo instalado) e em cycles/licencas (foto final)";
pub const TEXTO_RODAPE_ANDAMENTO: &str = "Pode continuar usando o computador.";
pub const TITULO_ERRO: &str = "A instalação não terminou";
pub const TITULO_MANUTENCAO: &str = "O que você quer fazer?";

/// As dicas do andamento, na ordem do desenho: (título, texto).
pub const DICAS: [(&str, &str); 4] = [
    (
        "DO SKETCHUP PARA CÁ",
        "Importe modelos em glTF, OBJ, Collada, 3DS e SketchUp (.skp) e transforme as peças em chapas.",
    ),
    (
        "DA TELA PARA A FÁBRICA",
        "Lista de corte, etiquetas, plano de corte e um DXF por peça com a furação em camadas.",
    ),
    (
        "UM MODELO SÓ",
        "Planta, elevação, corte e 3D saem do mesmo desenho. Mudou um, mudam todos.",
    ),
    (
        "CANTOS PRONTOS",
        "Armários em L e U com canto cego, aberto ou a 45°, já com as ferragens de canto.",
    ),
];

/// Um crédito da lista da aba Créditos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credito {
    pub nome: &'static str,
    pub uso: &'static str,
    pub licenca: &'static str,
}

/// Os créditos, na ordem do desenho (incluindo as fontes CC0 do acervo de materiais). Os da foto final
/// (Cycles, Open Image Denoise etc.) não estão aqui: entram por `creditos_para`, só com o componente `cycles`.
pub const CREDITOS: [Credito; 15] = [
    Credito {
        nome: "Slint",
        uso: "Telas e janelas",
        licenca: "Royalty-free 2.0",
    },
    Credito {
        nome: "wgpu",
        uso: "Vista 3D e render",
        licenca: "MIT ou Apache-2.0",
    },
    Credito {
        nome: "acadrust",
        uso: "Leitura de DWG",
        licenca: "MPL-2.0",
    },
    Credito {
        nome: "ifc-lite",
        uso: "Leitura de IFC",
        licenca: "MPL-2.0",
    },
    Credito {
        nome: "ufbx",
        uso: "Leitura de FBX",
        licenca: "MIT ou Unlicense",
    },
    Credito {
        nome: "cavalier_contours",
        uso: "Trajetória da fresa",
        licenca: "MIT ou Apache-2.0",
    },
    Credito {
        nome: "serde_json",
        uso: "Arquivos .axarq",
        licenca: "MIT ou Apache-2.0",
    },
    Credito {
        nome: "OpenSKP",
        uso: "Leitura de .skp",
        licenca: "MIT",
    },
    Credito {
        nome: "SketchCraft",
        uso: "Vista 2D do corte 3D",
        licenca: "MIT",
    },
    Credito {
        nome: "manifold-rust",
        uso: "União de peças com curvas e furos",
        licenca: "Apache-2.0",
    },
    Credito {
        nome: "bin-packing",
        uso: "Plano de corte com menos chapas",
        licenca: "MIT",
    },
    Credito {
        nome: "Poly Haven",
        uso: "Acervo de materiais, céus e objetos 3D",
        licenca: "CC0-1.0",
    },
    Credito {
        nome: "ambientCG",
        uso: "Acervo de materiais PBR",
        licenca: "CC0-1.0",
    },
    Credito {
        nome: "Physically Based",
        uso: "Valores físicos de referência",
        licenca: "CC0-1.0",
    },
    Credito {
        nome: "Sweet Home 3D / BlendSwap",
        uso: "Objetos 3D do acervo (pacote de objetos)",
        licenca: "CC0-1.0",
    },
];

/// O crédito dos modelos extras (CC BY 4.0, que pede citar o autor). Não fica na lista fixa: só
/// aparece quando os modelos extras estão no pacote ou na instalação (`creditos_para`).
pub const CREDITO_EXTRA: Credito = Credito {
    nome: "Amazon Berkeley Objects",
    uso: "Modelos extras, adaptados (© Amazon.com)",
    licenca: "CC BY 4.0",
};

/// Os créditos do leitor de .rvt, só com o programa compilado com a chave `rvt` (`PacoteInfo::leitor_de_revit`).
pub const CREDITOS_DO_REVIT: [Credito; 2] = [
    Credito {
        nome: "rvt",
        uso: "Leitura de projetos do Revit, em teste (© 2026 Griffin Long)",
        licenca: "Apache-2.0",
    },
    Credito {
        nome: "windows-sys",
        uso: "Limite de memória da leitura do Revit (© Microsoft)",
        licenca: "MIT ou Apache-2.0",
    },
];

/// Os créditos da foto final (Cycles e as bibliotecas dele), só com o componente `cycles` no pacote ou na
/// instalação (`creditos_para`).
pub const CREDITOS_DA_FOTO_FINAL: [Credito; 6] = [
    Credito {
        nome: "Cycles",
        uso: "Foto final (© Blender Foundation)",
        licenca: "Apache-2.0",
    },
    Credito {
        nome: "Open Image Denoise",
        uso: "Limpeza do ruído da foto final (© Intel)",
        licenca: "Apache-2.0",
    },
    Credito {
        nome: "Embree",
        uso: "Cálculo dos raios da foto final (© Intel)",
        licenca: "Apache-2.0",
    },
    Credito {
        nome: "libpng",
        uso: "Imagens da foto final",
        licenca: "libpng-2.0",
    },
    Credito {
        nome: "libjpeg-turbo",
        uso: "Imagens da foto final (Independent JPEG Group)",
        licenca: "BSD-3-Clause e IJG",
    },
    Credito {
        nome: "libtiff",
        uso: "Imagens da foto final",
        licenca: "libtiff",
    },
];

/// Se o motor da foto final (`cycles`) está no pacote ou na instalação: aí entram os créditos dele e o
/// rodapé da aba cita `cycles/licencas`.
fn tem_motor_da_foto_final(entrada: &Entrada) -> bool {
    entrada
        .pacote
        .componentes
        .iter()
        .any(|c| c.id == COMPONENTE_CYCLES)
        || entrada
            .instalacao
            .as_ref()
            .is_some_and(|i| i.componentes.iter().any(|c| c == COMPONENTE_CYCLES))
}

/// Os créditos da aba, na ordem do desenho: os fixos, os do leitor de .rvt, se o programa o leva, os da
/// foto final se o motor (`cycles`) está no pacote ou na instalação, e, se os modelos extras estão no
/// pacote ou na instalação (e no disco), o do extra no fim.
pub fn creditos_para(entrada: &Entrada) -> Vec<Credito> {
    let no_pacote = entrada
        .pacote
        .componentes
        .iter()
        .any(|c| c.id == COMPONENTE_EXTRA);
    let instalado = entrada
        .instalacao
        .as_ref()
        .is_some_and(|i| i.componentes.iter().any(|c| c == COMPONENTE_EXTRA));
    let mut lista = CREDITOS.to_vec();
    if entrada.pacote.leitor_de_revit {
        lista.extend(CREDITOS_DO_REVIT);
    }
    if tem_motor_da_foto_final(entrada) {
        lista.extend(CREDITOS_DA_FOTO_FINAL);
    }
    if no_pacote || instalado {
        lista.push(CREDITO_EXTRA);
    }
    lista
}

/// Os dados do computador, lidos pelo `main` (no Windows) antes de abrir a tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computador {
    /// Texto da versão do Windows, como deve aparecer (ex.: "Windows 11 (25H2)").
    pub versao_windows: String,
    pub windows_64: bool,
    /// Nome da placa de vídeo; `None` quando não achou nenhuma (aparece "não encontrada").
    pub placa: Option<String>,
    /// A placa tem DirectX 12 (nível 11_0) ou Vulkan.
    pub placa_atende: bool,
    /// Espaço livre no disco da pasta de instalação que vale agora, em bytes (medido pela janela).
    pub espaco_livre: u64,
}

/// Um componente do pacote embutido, com o tamanho em bytes (o `programa` é o obrigatório).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentePacote {
    pub id: String,
    pub tamanho: u64,
    /// Quantos modelos (arquivos `.glb`) o componente traz. Vale para os pacotes de biblioteca; o
    /// rótulo "Objetos 3D (150 modelos)" sai daqui, não de um texto fixo.
    pub modelos: u32,
}

/// O que o pacote embutido informa: a versão, os componentes com tamanho e o tamanho do
/// executável do instalador (que é copiado como `manutencao.exe` para a pasta instalada).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacoteInfo {
    pub versao: String,
    pub componentes: Vec<ComponentePacote>,
    /// Tamanho em bytes do executável do instalador (inclui o overlay ZIP quando houver).
    pub tamanho_instalador: u64,
    /// O programa do pacote leva o leitor de .rvt: é o instalador de teste.
    pub leitor_de_revit: bool,
}

/// Uma instalação achada pelo `main` (registro do Windows ou `instalacao.json` na pasta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalacaoAtual {
    pub versao: String,
    pub pasta: PathBuf,
    pub escopo: Escopo,
    /// Os componentes do registro. Vazio quando não se sabe (registro do Windows sem `instalacao.json`).
    pub componentes: Vec<String>,
}

/// Tudo o que o fluxo precisa para começar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrada {
    pub computador: Computador,
    pub pacote: PacoteInfo,
    /// `Some` abre o modo de manutenção; `None` abre a instalação.
    pub instalacao: Option<InstalacaoAtual>,
    /// Pasta sugerida para "Todos os usuários" (`local::pasta_padrao`).
    pub pasta_todos: PathBuf,
    /// Pasta sugerida para "Só para mim" (`local::pasta_padrao`).
    pub pasta_so_mim: PathBuf,
}

/// Modo da janela: instalar (5 passos) ou manutenção de uma instalação achada (4 passos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Instalar,
    Manutencao,
}

/// As telas do desenho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tela {
    Boasvindas,
    Licenca,
    Local,
    Andamento,
    Fim,
    Erro,
    Manutencao,
    Confirmar,
}

/// As abas da tela de licença.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aba {
    Contrato,
    Creditos,
}

/// As operações. `Instalar` só aparece em `Comando`; na manutenção a escolha é entre as outras.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operacao {
    Instalar,
    Atualizar,
    Reparar,
    Desinstalar,
}

/// As opções da tela Local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opcao {
    Atalho,
    AbrirAxarq,
    Acervo,
    Objetos,
    Extra,
    Cycles,
}

/// Situação de um passo do painel ou de uma etapa da operação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacao {
    Feita,
    Agora,
    Depois,
}

/// Estilo visual de um botão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estilo {
    Secundario,
    Primario,
    Perigo,
}

/// Cada clique ou escolha que a tela pode mandar. O sentido depende da tela atual (por
/// exemplo, `Cancelar` fecha na boas-vindas e cancela a operação no andamento).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesto {
    Comecar,
    Avancar,
    Voltar,
    Cancelar,
    Instalar,
    Concluir,
    Continuar,
    Confirmar,
    Fechar,
    CopiarDetalhes,
    OutraPasta,
    TentarDeNovo,
    AlterarPasta,
    MostrarContrato,
    MostrarCreditos,
    AlternarAceite,
    EscolherEscopo(Escopo),
    AlternarOpcao(Opcao),
    AlternarApagarConfig,
    AlternarAbrirPrograma,
    EscolherAcao(Operacao),
}

/// O que o `main` deve fazer. Devolvido por [`Fluxo::acionar`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Comando {
    Instalar(PedidoInstalar),
    Atualizar(PedidoAtualizar),
    Reparar(PedidoReparar),
    Desinstalar(PedidoDesinstalar),
    /// Liga a flag de cancelamento do `Contexto`. A operação termina com `Falhou(Cancelado)`.
    CancelarOperacao,
    /// Abre o diálogo de pasta; a escolha volta por [`Fluxo::definir_pasta`].
    EscolherPasta,
    /// Copia os detalhes do erro para a área de transferência.
    CopiarDetalhes(String),
    /// Fecha o instalador. Com `Some(pasta)`, o processo normal (não elevado) abre o programa
    /// instalado nessa pasta, sem esperar.
    Fechar {
        abrir_programa: Option<PathBuf>,
    },
}

impl Comando {
    /// A operação que este comando executa, se for uma delas.
    pub fn operacao(&self) -> Option<Operacao> {
        match self {
            Comando::Instalar(_) => Some(Operacao::Instalar),
            Comando::Atualizar(_) => Some(Operacao::Atualizar),
            Comando::Reparar(_) => Some(Operacao::Reparar),
            Comando::Desinstalar(_) => Some(Operacao::Desinstalar),
            _ => None,
        }
    }

    /// A pasta da instalação, se o comando trabalha numa.
    pub fn pasta(&self) -> Option<&Path> {
        match self {
            Comando::Instalar(p) => Some(&p.pasta),
            Comando::Atualizar(p) => Some(&p.pasta),
            Comando::Reparar(p) => Some(&p.pasta),
            Comando::Desinstalar(p) => Some(&p.pasta),
            _ => None,
        }
    }
}

/// O que o `main` informa ao fluxo: andamento, conclusão ou falha da operação em curso.
#[derive(Clone, Debug)]
pub enum Evento {
    Andamento(Andamento),
    Concluido(Relatorio),
    Falhou(Erro),
}

/// Um botão da barra de baixo, com o rótulo e o estado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotaoVista {
    pub gesto: Gesto,
    pub rotulo: &'static str,
    pub habilitado: bool,
    pub estilo: Estilo,
}

/// Um passo do painel lateral.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassoPainel {
    /// "01", "02"...
    pub numero: String,
    pub nome: &'static str,
    pub situacao: Situacao,
}

/// Uma linha da lista "ESTE COMPUTADOR" (boas-vindas).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requisito {
    pub nome: &'static str,
    pub valor: String,
    /// Atende ao requisito. Quando não atende, a tela mostra o ⚠ âmbar.
    pub atende: bool,
    /// Os críticos (64 bits e espaço) bloqueiam o botão Começar.
    pub critico: bool,
}

/// Uma opção da tela Local.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoVista {
    pub opcao: Opcao,
    pub nome: String,
    /// Nota embaixo do nome: "OPCIONAL · 400 MB", "não incluído nesta versão" ou vazia.
    pub nota: String,
    pub ligado: bool,
    /// Falso quando o pacote não tem o componente (a opção fica desabilitada).
    pub disponivel: bool,
    /// Uma linha de explicação embaixo da opção (só o extra tem); vazia quando não há.
    pub ajuda: String,
}

/// Uma ação da tela Escolher (manutenção).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcaoVista {
    pub operacao: Operacao,
    pub nome: &'static str,
    pub texto: &'static str,
    /// "NOVA x.y.z", só em Atualizar.
    pub selo: Option<String>,
    pub escolhida: bool,
}

/// A opção "Apagar também minhas configurações" da confirmação de desinstalação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApagarConfig {
    pub marcado: bool,
    pub texto: &'static str,
    pub nota: &'static str,
}

/// A tela de confirmação da ação escolhida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmacao {
    pub titulo: &'static str,
    pub texto: &'static str,
    /// Uma linha sobre os componentes na atualização (vazia quando não há o que dizer).
    pub nota: String,
    pub aviso: &'static str,
    /// Desinstalar usa o aviso verde ("seus projetos não são apagados").
    pub aviso_verde: bool,
    pub rotulo_botao: &'static str,
    pub estilo: Estilo,
    /// Só na desinstalação.
    pub apagar: Option<ApagarConfig>,
}

/// Uma etapa da operação em curso, com a situação pela fração do andamento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EtapaVista {
    pub nome: &'static str,
    pub situacao: Situacao,
}

/// A tela de andamento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndamentoVista {
    /// INSTALANDO, ATUALIZANDO, REPARANDO ou DESINSTALANDO.
    pub rotulo: &'static str,
    /// 0 a 100, arredondado para baixo.
    pub percentual: u8,
    pub etapas: Vec<EtapaVista>,
    /// "Conferindo os arquivos…", ou "Finalizando…" com 100%.
    pub etapa_atual: String,
    /// Dicas só na instalação e na atualização.
    pub dica: Option<(&'static str, &'static str)>,
    /// Cancelamento pedido; a operação ainda não terminou de desfazer.
    pub cancelando: bool,
}

/// A tela de conclusão ("Pronto").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fim {
    pub titulo: &'static str,
    pub texto: &'static str,
    /// Lembrete do mouse, só na instalação.
    pub lembrete_mouse: Option<&'static str>,
    /// Mostra a caixa "Abrir o Axiordos Arq agora" (instalação e atualização).
    pub pode_abrir: bool,
    pub abrir_marcado: bool,
}

/// Os dados fixos de cada ação de manutenção: (nome, texto).
const ACOES_MANUTENCAO: [(Operacao, &str, &str); 3] = [
    (
        Operacao::Atualizar,
        "Atualizar",
        "Instala a versão nova. Projetos e configurações ficam como estão.",
    ),
    (
        Operacao::Reparar,
        "Reparar",
        "Repõe arquivos do programa que faltam ou foram alterados.",
    ),
    (
        Operacao::Desinstalar,
        "Desinstalar",
        "Remove o programa. Seus projetos .axarq não são apagados.",
    ),
];

/// Uma etapa da lista de uma operação (o `etapasDe` do script).
fn etapas_de(comando: &Comando) -> Vec<&'static str> {
    match comando {
        Comando::Atualizar(_) => vec![
            "Guardando a versão atual (para voltar, se der erro)",
            "Copiando a versão nova",
            "Conferindo os arquivos",
            "Atualizando atalhos",
        ],
        Comando::Reparar(_) => vec![
            "Conferindo os arquivos instalados",
            "Repondo arquivos faltando ou alterados",
            "Refazendo atalhos e a associação .axarq",
        ],
        Comando::Desinstalar(p) => {
            let mut etapas = vec![
                "Fechando o Axiordos Arq",
                "Removendo o programa",
                "Removendo atalhos e a associação .axarq",
            ];
            if p.apagar_config {
                etapas.push("Apagando suas configurações");
            }
            etapas
        }
        Comando::Instalar(p) => {
            let mut etapas = vec!["Conferindo o computador", "Copiando o programa"];
            let com_acervo = p
                .componentes_opcionais
                .iter()
                .any(|c| c == COMPONENTE_ACERVO)
                || (p.componentes_opcionais.is_empty() && p.todos_componentes);
            let com_cycles = p
                .componentes_opcionais
                .iter()
                .any(|c| c == COMPONENTE_CYCLES)
                || (p.componentes_opcionais.is_empty() && p.todos_componentes);
            if com_acervo {
                etapas.push("Instalando o acervo de materiais");
            }
            let com_objetos = p
                .componentes_opcionais
                .iter()
                .any(|c| c == COMPONENTE_OBJETOS)
                || (p.componentes_opcionais.is_empty() && p.todos_componentes);
            let com_extra = p
                .componentes_opcionais
                .iter()
                .any(|c| c == COMPONENTE_EXTRA)
                || (p.componentes_opcionais.is_empty() && p.todos_componentes);
            if com_objetos {
                etapas.push("Instalando os objetos 3D");
            }
            if com_extra {
                etapas.push("Instalando os modelos extras");
            }
            if com_cycles {
                etapas.push("Instalando o motor de render final");
            }
            if p.associar {
                etapas.push("Associando arquivos .axarq");
            }
            etapas.push("Criando atalhos");
            etapas
        }
        _ => Vec::new(),
    }
}

/// O rótulo de um pacote de biblioteca com a quantidade de modelos que ele traz: "Objetos 3D (150
/// modelos)". Sem modelos (ou sem o pacote), fica só o nome.
fn rotulo_de_modelos(base: &str, modelos: u32) -> String {
    match modelos {
        0 => base.to_string(),
        1 => format!("{base} (1 modelo)"),
        n => format!("{base} ({n} modelos)"),
    }
}

/// Rótulo em maiúsculas da operação, para o andamento.
fn rotulo(operacao: Operacao) -> &'static str {
    match operacao {
        Operacao::Instalar => "INSTALANDO",
        Operacao::Atualizar => "ATUALIZANDO",
        Operacao::Reparar => "REPARANDO",
        Operacao::Desinstalar => "DESINSTALANDO",
    }
}

/// Textos de título e de fim de cada operação (o `FIM` do script).
fn texto_fim(operacao: Operacao) -> (&'static str, &'static str) {
    match operacao {
        Operacao::Instalar => (
            "Tudo pronto",
            "O Axiordos Arq está instalado. Ele fica no menu Iniciar e na área de trabalho.",
        ),
        Operacao::Atualizar => (
            "Atualizado",
            "O Axiordos Arq está na versão nova. Seus projetos abrem como antes.",
        ),
        Operacao::Reparar => (
            "Instalação reparada",
            "Os arquivos do programa foram conferidos e repostos.",
        ),
        Operacao::Desinstalar => (
            "Desinstalado",
            "O Axiordos Arq foi removido deste computador. Seus projetos .axarq continuam onde estavam.",
        ),
    }
}

/// Título, texto, aviso e rótulo do botão de cada confirmação (o `CONF` do script).
fn textos_confirmacao(
    operacao: Operacao,
) -> (&'static str, &'static str, &'static str, &'static str) {
    match operacao {
        Operacao::Atualizar => (
            "Atualizar o Axiordos Arq",
            "O programa será fechado durante a atualização. Salve o que estiver aberto antes de continuar.",
            "Se algo der errado, o instalador volta sozinho para a versão atual.",
            "Atualizar agora",
        ),
        Operacao::Reparar => (
            "Reparar a instalação",
            "O instalador confere cada arquivo do programa e repõe o que estiver faltando ou alterado.",
            "Seus projetos e configurações não são alterados.",
            "Reparar agora",
        ),
        Operacao::Desinstalar => (
            "Desinstalar o Axiordos Arq",
            "O programa, os atalhos e a associação de arquivos .axarq serão removidos deste computador.",
            "Seus projetos .axarq não são apagados: ficam nas pastas onde você salvou.",
            "Desinstalar",
        ),
        Operacao::Instalar => ("Instalar o Axiordos Arq", "", "", "Instalar"),
    }
}

/// `true` quando `nova` é mais nova que `atual` (números separados por ponto, comparados um a
/// um; partes faltando valem zero). Versão que não é só números não conta como mais nova.
fn versao_mais_nova(nova: &str, atual: &str) -> bool {
    fn partes(versao: &str) -> Option<Vec<u64>> {
        versao.split('.').map(|p| p.parse::<u64>().ok()).collect()
    }
    let (Some(n), Some(a)) = (partes(nova), partes(atual)) else {
        return false;
    };
    for i in 0..n.len().max(a.len()) {
        let x = n.get(i).copied().unwrap_or(0);
        let y = a.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Um tamanho para a tela: "164 MB" até 1 GB; depois "1,5 GB" (vírgula, como no português).
pub fn formatar_tamanho(bytes: u64) -> String {
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    if bytes < GB {
        format!("{} MB", bytes.div_ceil(MB))
    } else {
        let decimos = (u128::from(bytes) * 10 + u128::from(GB) / 2) / u128::from(GB);
        format!("{},{} GB", decimos / 10, decimos % 10)
    }
}

/// As opções marcadas na tela Local (a instalação parte delas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Opcoes {
    atalho: bool,
    abrir_axarq: bool,
    acervo: bool,
    objetos: bool,
    extra: bool,
    cycles: bool,
}

/// A operação em curso: o que a tela de andamento mostra.
#[derive(Clone, Debug)]
struct Execucao {
    operacao: Operacao,
    etapas: Vec<&'static str>,
    fracao: f32,
    cancelando: bool,
}

/// A máquina de estados. Crie com [`Fluxo::novo`] e alimente com [`Fluxo::acionar`] e
/// [`Fluxo::evento`].
#[derive(Clone, Debug)]
pub struct Fluxo {
    dados: Entrada,
    modo: Modo,
    tela: Tela,
    aba: Aba,
    aceite: bool,
    escopo: Escopo,
    pasta_escolhida: Option<PathBuf>,
    opcoes: Opcoes,
    acao: Operacao,
    apagar_config: bool,
    abrir_programa: bool,
    execucao: Option<Execucao>,
    ultimo_pedido: Option<Comando>,
    ultima_operacao: Option<Operacao>,
    relatorio: Option<Relatorio>,
    erro: Option<Erro>,
    dica: usize,
}

impl Fluxo {
    /// Começa o fluxo. Com instalação achada, abre a manutenção; senão, as boas-vindas.
    pub fn novo(dados: Entrada) -> Fluxo {
        let escopo = dados
            .instalacao
            .as_ref()
            .map_or(Escopo::TodosUsuarios, |i| i.escopo);
        let instalado = dados.instalacao.is_some();
        let mut fluxo = Fluxo {
            dados,
            modo: if instalado {
                Modo::Manutencao
            } else {
                Modo::Instalar
            },
            tela: if instalado {
                Tela::Manutencao
            } else {
                Tela::Boasvindas
            },
            aba: Aba::Contrato,
            aceite: false,
            escopo,
            pasta_escolhida: None,
            opcoes: Opcoes {
                atalho: true,
                abrir_axarq: true,
                acervo: true,
                // Os objetos 3D vêm marcados; o extra (crédito obrigatório) vem desmarcado.
                objetos: true,
                extra: false,
                cycles: false,
            },
            acao: Operacao::Reparar,
            apagar_config: false,
            abrir_programa: true,
            execucao: None,
            ultimo_pedido: None,
            ultima_operacao: None,
            relatorio: None,
            erro: None,
            dica: 0,
        };
        // Atualizar é a ação sugerida quando há versão nova; senão, reparar.
        if fluxo.atualizacao_disponivel() {
            fluxo.acao = Operacao::Atualizar;
        }
        fluxo
    }

    /// Abre a tela de erro sem operação em curso (por exemplo, quando a recuperação da pasta
    /// falha ao abrir). "Tentar de novo" fica desabilitado.
    pub fn falha_ao_abrir(&mut self, erro: Erro) {
        self.execucao = None;
        self.ultimo_pedido = None;
        self.ultima_operacao = None;
        self.erro = Some(erro);
        self.tela = Tela::Erro;
    }

    /// Recebe a escolha de pasta feita no diálogo. Pasta vazia é ignorada.
    pub fn definir_pasta(&mut self, pasta: PathBuf) {
        if self.modo == Modo::Instalar && !pasta.as_os_str().is_empty() {
            self.pasta_escolhida = Some(pasta);
        }
    }

    /// Abre a manutenção já com a ação pedida pela linha de comando (`--acao`, vinda de
    /// "Programas e Recursos"). Desinstalar vai direto à confirmação; as outras ficam marcadas na
    /// tela de manutenção. Devolve `false` (e não muda nada) se não há instalação ou a ação não
    /// está disponível.
    pub fn abrir_na_acao(&mut self, operacao: Operacao) -> bool {
        if self.tela != Tela::Manutencao || !self.acoes_disponiveis().contains(&operacao) {
            return false;
        }
        self.acao = operacao;
        if operacao == Operacao::Desinstalar {
            self.tela = Tela::Confirmar;
        }
        true
    }

    /// Aplica um clique. Devolve o comando que o `main` deve executar, se houver. Um gesto que
    /// não cabe na tela atual não faz nada e devolve `None`.
    pub fn acionar(&mut self, gesto: Gesto) -> Option<Comando> {
        // Enquanto há operação ou desfazer em curso, nada que feche o instalador vale (I3). O
        // Cancelar da própria andamento pede o cancelamento e continua valendo.
        let fecha = matches!(gesto, Gesto::Fechar | Gesto::Cancelar);
        if self.em_curso() && fecha && (self.tela, gesto) != (Tela::Andamento, Gesto::Cancelar) {
            return None;
        }
        match (self.tela, gesto) {
            (Tela::Boasvindas, Gesto::Comecar) => {
                if self.comecar_habilitado() {
                    self.tela = Tela::Licenca;
                }
                None
            }
            (Tela::Boasvindas, Gesto::Cancelar) => Some(Comando::Fechar {
                abrir_programa: None,
            }),
            (Tela::Licenca, Gesto::Voltar) => {
                self.tela = Tela::Boasvindas;
                None
            }
            (Tela::Licenca, Gesto::Avancar) => {
                if self.aceite {
                    self.tela = Tela::Local;
                }
                None
            }
            (Tela::Licenca, Gesto::AlternarAceite) => {
                self.aceite = !self.aceite;
                None
            }
            (Tela::Licenca, Gesto::MostrarContrato) => {
                self.aba = Aba::Contrato;
                None
            }
            (Tela::Licenca, Gesto::MostrarCreditos) => {
                self.aba = Aba::Creditos;
                None
            }
            (Tela::Local, Gesto::Voltar) => {
                self.tela = Tela::Licenca;
                None
            }
            (Tela::Local, Gesto::EscolherEscopo(escopo)) => {
                self.trocar_escopo_se_preciso(escopo);
                None
            }
            (Tela::Local, Gesto::AlternarOpcao(opcao)) => {
                self.alternar_opcao(opcao);
                None
            }
            (Tela::Local, Gesto::AlterarPasta) => Some(Comando::EscolherPasta),
            (Tela::Local, Gesto::Instalar) => {
                if self.instalar_habilitado() {
                    let pedido = Comando::Instalar(self.pedido_instalar());
                    self.iniciar(pedido)
                } else {
                    None
                }
            }
            (Tela::Andamento, Gesto::Cancelar) => self.cancelar(),
            (Tela::Fim, Gesto::Concluir) => Some(Comando::Fechar {
                abrir_programa: self.destino_abrir(),
            }),
            (Tela::Fim, Gesto::AlternarAbrirPrograma) => {
                if self.pode_abrir_programa() {
                    self.abrir_programa = !self.abrir_programa;
                }
                None
            }
            (Tela::Erro, Gesto::CopiarDetalhes) => self
                .erro
                .as_ref()
                .map(|e| Comando::CopiarDetalhes(e.detalhes())),
            (Tela::Erro, Gesto::OutraPasta) => {
                if self.modo == Modo::Instalar {
                    self.tela = Tela::Local;
                    Some(Comando::EscolherPasta)
                } else {
                    None
                }
            }
            (Tela::Erro, Gesto::TentarDeNovo) => {
                if self.pode_tentar_de_novo() {
                    let pedido = self.ultimo_pedido.clone()?;
                    self.iniciar(pedido)
                } else {
                    None
                }
            }
            (Tela::Manutencao | Tela::Erro, Gesto::Fechar) => Some(Comando::Fechar {
                abrir_programa: None,
            }),
            (Tela::Manutencao, Gesto::EscolherAcao(operacao)) => {
                if self.acoes_disponiveis().contains(&operacao) {
                    self.acao = operacao;
                }
                None
            }
            (Tela::Manutencao, Gesto::Continuar) => {
                self.tela = Tela::Confirmar;
                None
            }
            (Tela::Confirmar, Gesto::Voltar) => {
                self.tela = Tela::Manutencao;
                None
            }
            (Tela::Confirmar, Gesto::AlternarApagarConfig) => {
                if self.acao == Operacao::Desinstalar {
                    self.apagar_config = !self.apagar_config;
                }
                None
            }
            (Tela::Confirmar, Gesto::Confirmar) => {
                let pedido = self.comando_de_manutencao()?;
                self.iniciar(pedido)
            }
            _ => None,
        }
    }

    /// Aplica o andamento, a conclusão ou a falha da operação em curso.
    ///
    /// Depois de "Cancelar", a tela já voltou para Local ou Manutenção; quando o motor termina
    /// de desfazer, o `Falhou(Cancelado)` só limpa a operação. Um `Concluido` que chega depois
    /// do cancelamento leva ao fim, porque a instalação terminou de verdade.
    pub fn evento(&mut self, evento: Evento) {
        match evento {
            Evento::Andamento(andamento) => {
                if let Some(execucao) = self.execucao.as_mut() {
                    let fracao = if andamento.fracao.is_nan() {
                        0.0
                    } else {
                        andamento.fracao.clamp(0.0, 1.0)
                    };
                    // A barra não volta: o motor pode repetir o último passo ao desfazer.
                    execucao.fracao = execucao.fracao.max(fracao);
                }
            }
            Evento::Concluido(relatorio) => {
                if self.execucao.take().is_some() {
                    self.relatorio = Some(relatorio);
                    self.tela = Tela::Fim;
                }
            }
            Evento::Falhou(erro) => {
                if self.execucao.take().is_none() {
                    return;
                }
                if erro.codigo != Codigo::Cancelado {
                    self.erro = Some(erro);
                    self.tela = Tela::Erro;
                } else if self.tela == Tela::Andamento {
                    self.tela = self.tela_de_volta();
                }
            }
        }
    }

    /// Avança a dica do andamento (o `telas` chama a cada 4,2 s).
    pub fn proxima_dica(&mut self) {
        self.dica = (self.dica + 1) % DICAS.len();
    }

    /// Índice da dica que vale agora (a janela mostra a dica com esse índice).
    pub fn indice_dica(&self) -> usize {
        self.dica
    }

    /// Guarda o espaço livre medido na pasta de instalação que vale agora (o `telas` mede ao
    /// trocar escopo ou pasta). Afeta o rodapé da tela Local e a habilitação de Começar/Instalar.
    pub fn definir_espaco_livre(&mut self, bytes: u64) {
        self.dados.computador.espaco_livre = bytes;
    }

    // ----- consultas para a tela -----

    pub fn modo(&self) -> Modo {
        self.modo
    }

    pub fn tela(&self) -> Tela {
        self.tela
    }

    pub fn aba(&self) -> Aba {
        self.aba
    }

    pub fn aceite(&self) -> bool {
        self.aceite
    }

    pub fn escopo(&self) -> Escopo {
        self.escopo
    }

    /// A pasta de instalação que vale agora: a escolhida, a sugerida pelo escopo, ou a da
    /// instalação achada na manutenção.
    pub fn pasta(&self) -> PathBuf {
        if self.modo == Modo::Manutencao {
            return self
                .dados
                .instalacao
                .as_ref()
                .map(|i| i.pasta.clone())
                .unwrap_or_default();
        }
        self.pasta_escolhida
            .clone()
            .unwrap_or_else(|| match self.escopo {
                Escopo::TodosUsuarios => self.dados.pasta_todos.clone(),
                Escopo::SoParaMim => self.dados.pasta_so_mim.clone(),
            })
    }

    pub fn acao(&self) -> Operacao {
        self.acao
    }

    pub fn apagar_config(&self) -> bool {
        self.apagar_config
    }

    pub fn abrir_programa(&self) -> bool {
        self.abrir_programa
    }

    /// Há operação rodando (ou sendo desfeita depois de um cancelamento).
    pub fn em_curso(&self) -> bool {
        self.execucao.is_some()
    }

    /// Código de saída do processo ao fechar (N2). Só a última operação concluída vale 0 (o pai
    /// então pode apagar a configuração, se a desinstalação pediu); a tela de erro sai com
    /// `CODIGO_ERRO`; o resto (Cancelar, Fechar sem operação, X fora de operação) sai com
    /// `CODIGO_FECHADO_SEM_CONCLUIR`.
    pub fn codigo_de_saida(&self) -> u32 {
        if self.relatorio.is_some() {
            CODIGO_CONCLUIDO
        } else if self.tela == Tela::Erro {
            CODIGO_ERRO
        } else {
            CODIGO_FECHADO_SEM_CONCLUIR
        }
    }

    pub fn cancelando(&self) -> bool {
        self.execucao.as_ref().is_some_and(|e| e.cancelando)
    }

    /// O erro mostrado na tela de erro.
    pub fn erro(&self) -> Option<&Erro> {
        self.erro.as_ref()
    }

    /// O relatório da última operação concluída.
    pub fn relatorio(&self) -> Option<&Relatorio> {
        self.relatorio.as_ref()
    }

    /// Título da tela atual.
    pub fn titulo(&self) -> &'static str {
        match self.tela {
            Tela::Boasvindas => "Bem-vindo ao Axiordos Arq",
            Tela::Licenca => "Licença e créditos",
            Tela::Local => "Local da instalação",
            Tela::Andamento => self.execucao.as_ref().map_or("", |e| rotulo(e.operacao)),
            Tela::Fim => self.fim().titulo,
            Tela::Erro => TITULO_ERRO,
            Tela::Manutencao => TITULO_MANUTENCAO,
            Tela::Confirmar => self.confirmacao().titulo,
        }
    }

    /// Rodapé da tela atual (vazio quando a tela não tem).
    pub fn rodape(&self) -> String {
        match self.tela {
            Tela::Boasvindas => TEXTO_RODAPE_BOASVINDAS.to_string(),
            Tela::Licenca if self.aba == Aba::Creditos => {
                if tem_motor_da_foto_final(&self.dados) {
                    TEXTO_RODAPE_CREDITOS_DA_FOTO_FINAL.to_string()
                } else {
                    TEXTO_RODAPE_CREDITOS.to_string()
                }
            }
            Tela::Local => format!(
                "Espaço necessário: {} · livre: {}",
                formatar_tamanho(self.espaco_necessario()),
                formatar_tamanho(self.dados.computador.espaco_livre)
            ),
            Tela::Andamento => TEXTO_RODAPE_ANDAMENTO.to_string(),
            Tela::Manutencao => format!("Instalado em {}", self.pasta().display()),
            _ => String::new(),
        }
    }

    /// Os passos do painel lateral: 5 na instalação, 4 na manutenção.
    pub fn passos(&self) -> Vec<PassoPainel> {
        let nomes: &[&'static str] = match self.modo {
            Modo::Instalar => &["Boas-vindas", "Licença", "Local", "Instalação", "Pronto"],
            Modo::Manutencao => &["Escolher", "Confirmar", "Andamento", "Pronto"],
        };
        let atual = self.passo_atual();
        nomes
            .iter()
            .enumerate()
            .map(|(i, nome)| PassoPainel {
                numero: format!("{:02}", i + 1),
                nome,
                situacao: match i.cmp(&atual) {
                    std::cmp::Ordering::Less => Situacao::Feita,
                    std::cmp::Ordering::Equal => Situacao::Agora,
                    std::cmp::Ordering::Greater => Situacao::Depois,
                },
            })
            .collect()
    }

    /// Índice do passo destacado no painel.
    pub fn passo_atual(&self) -> usize {
        match (self.modo, self.tela) {
            (Modo::Instalar, Tela::Licenca) => 1,
            (Modo::Instalar, Tela::Local) => 2,
            (Modo::Instalar, Tela::Andamento | Tela::Erro) => 3,
            (Modo::Instalar, Tela::Fim) => 4,
            (Modo::Manutencao, Tela::Confirmar) => 1,
            (Modo::Manutencao, Tela::Andamento | Tela::Erro) => 2,
            (Modo::Manutencao, Tela::Fim) => 3,
            _ => 0,
        }
    }

    /// Os botões da barra de baixo da tela atual, na ordem do desenho.
    pub fn botoes(&self) -> Vec<BotaoVista> {
        match self.tela {
            Tela::Boasvindas => vec![
                botao(
                    Gesto::Cancelar,
                    "Cancelar",
                    !self.em_curso(),
                    Estilo::Secundario,
                ),
                botao(
                    Gesto::Comecar,
                    "Começar",
                    self.comecar_habilitado(),
                    Estilo::Primario,
                ),
            ],
            Tela::Licenca => vec![
                botao(Gesto::Voltar, "Voltar", true, Estilo::Secundario),
                botao(Gesto::Avancar, "Avançar", self.aceite, Estilo::Primario),
            ],
            Tela::Local => vec![
                botao(Gesto::Voltar, "Voltar", true, Estilo::Secundario),
                botao(
                    Gesto::Instalar,
                    "Instalar",
                    self.instalar_habilitado(),
                    Estilo::Primario,
                ),
            ],
            Tela::Andamento => vec![botao(
                Gesto::Cancelar,
                if self.cancelando() {
                    "Cancelando…"
                } else {
                    "Cancelar"
                },
                !self.cancelando(),
                Estilo::Secundario,
            )],
            Tela::Fim => vec![botao(Gesto::Concluir, "Concluir", true, Estilo::Primario)],
            Tela::Erro => {
                let mut botoes = vec![botao(
                    Gesto::CopiarDetalhes,
                    "Copiar detalhes",
                    self.erro.is_some(),
                    Estilo::Secundario,
                )];
                if self.modo == Modo::Instalar {
                    botoes.push(botao(
                        Gesto::OutraPasta,
                        "Outra pasta",
                        true,
                        Estilo::Secundario,
                    ));
                }
                botoes.push(botao(
                    Gesto::Fechar,
                    "Fechar",
                    !self.em_curso(),
                    Estilo::Secundario,
                ));
                botoes.push(botao(
                    Gesto::TentarDeNovo,
                    "Tentar de novo",
                    self.pode_tentar_de_novo(),
                    Estilo::Primario,
                ));
                botoes
            }
            Tela::Manutencao => vec![
                botao(
                    Gesto::Fechar,
                    "Fechar",
                    !self.em_curso(),
                    Estilo::Secundario,
                ),
                botao(Gesto::Continuar, "Continuar", true, Estilo::Primario),
            ],
            Tela::Confirmar => {
                let confirmacao = self.confirmacao();
                vec![
                    botao(Gesto::Voltar, "Voltar", true, Estilo::Secundario),
                    botao(
                        Gesto::Confirmar,
                        confirmacao.rotulo_botao,
                        true,
                        confirmacao.estilo,
                    ),
                ]
            }
        }
    }

    /// As linhas de "ESTE COMPUTADOR" (boas-vindas).
    pub fn requisitos(&self) -> Vec<Requisito> {
        let c = &self.dados.computador;
        vec![
            Requisito {
                nome: "Windows 64 bits",
                valor: c.versao_windows.clone(),
                atende: c.windows_64,
                critico: true,
            },
            Requisito {
                nome: "Placa de vídeo com DirectX 12 ou Vulkan",
                valor: c
                    .placa
                    .clone()
                    .unwrap_or_else(|| "não encontrada".to_string()),
                atende: c.placa_atende,
                critico: false,
            },
            Requisito {
                nome: "Espaço livre no disco",
                valor: format!(
                    "{} de {}",
                    formatar_tamanho(c.espaco_livre),
                    formatar_tamanho(self.espaco_necessario())
                ),
                atende: self.cabe(),
                critico: true,
            },
        ]
    }

    /// As opções da tela Local.
    pub fn opcoes(&self) -> Vec<OpcaoVista> {
        let acervo = self.acervo_disponivel();
        let objetos = self.componente_disponivel(COMPONENTE_OBJETOS);
        let extra = self.componente_disponivel(COMPONENTE_EXTRA);
        let cycles = self.cycles_disponivel();
        vec![
            OpcaoVista {
                opcao: Opcao::Atalho,
                nome: "Atalho na área de trabalho".into(),
                nota: String::new(),
                ligado: self.opcoes.atalho,
                disponivel: true,
                ajuda: String::new(),
            },
            OpcaoVista {
                opcao: Opcao::AbrirAxarq,
                nome: "Abrir arquivos .axarq com o Axiordos Arq".into(),
                nota: String::new(),
                ligado: self.opcoes.abrir_axarq,
                disponivel: true,
                ajuda: String::new(),
            },
            OpcaoVista {
                opcao: Opcao::Acervo,
                nome: "Acervo de materiais, céus e objetos 3D".into(),
                nota: if acervo {
                    format!(
                        "OPCIONAL · {}",
                        formatar_tamanho(self.tamanho_do_componente(COMPONENTE_ACERVO))
                    )
                } else {
                    NOTA_ACERVO_INDISPONIVEL.to_string()
                },
                ligado: acervo && self.opcoes.acervo,
                disponivel: acervo,
                ajuda: String::new(),
            },
            OpcaoVista {
                opcao: Opcao::Objetos,
                nome: rotulo_de_modelos(
                    "Objetos 3D",
                    self.modelos_do_componente(COMPONENTE_OBJETOS),
                ),
                nota: if objetos {
                    format!(
                        "OPCIONAL · {}",
                        formatar_tamanho(self.tamanho_do_componente(COMPONENTE_OBJETOS))
                    )
                } else {
                    NOTA_ACERVO_INDISPONIVEL.to_string()
                },
                ligado: objetos && self.opcoes.objetos,
                disponivel: objetos,
                ajuda: String::new(),
            },
            OpcaoVista {
                opcao: Opcao::Extra,
                nome: if extra {
                    NOME_EXTRA.into()
                } else {
                    NOME_EXTRA_AUSENTE.into()
                },
                nota: if extra {
                    format!(
                        "OPCIONAL · {}",
                        formatar_tamanho(self.tamanho_do_componente(COMPONENTE_EXTRA))
                    )
                } else {
                    NOTA_ACERVO_INDISPONIVEL.to_string()
                },
                ligado: extra && self.opcoes.extra,
                disponivel: extra,
                // Sem o extra no pacote, a explicação do crédito não aparece (a opção está apagada).
                ajuda: if extra {
                    AJUDA_EXTRA.into()
                } else {
                    String::new()
                },
            },
            OpcaoVista {
                opcao: Opcao::Cycles,
                nome: "Motor de render final (Cycles)".into(),
                nota: if cycles {
                    format!(
                        "OPCIONAL · {}",
                        formatar_tamanho(self.tamanho_do_componente(COMPONENTE_CYCLES))
                    )
                } else {
                    NOTA_CYCLES_INDISPONIVEL.to_string()
                },
                ligado: cycles && self.opcoes.cycles,
                disponivel: cycles,
                // Sem o motor no pacote, a explicação não aparece (a opção está apagada).
                ajuda: if cycles {
                    AJUDA_CYCLES.into()
                } else {
                    String::new()
                },
            },
        ]
    }

    /// As ações da manutenção. Atualizar só aparece com versão mais nova.
    pub fn acoes(&self) -> Vec<AcaoVista> {
        let disponiveis = self.acoes_disponiveis();
        ACOES_MANUTENCAO
            .iter()
            .filter(|(operacao, _, _)| disponiveis.contains(operacao))
            .map(|(operacao, nome, texto)| AcaoVista {
                operacao: *operacao,
                nome,
                texto,
                selo: (*operacao == Operacao::Atualizar)
                    .then(|| format!("NOVA {}", self.dados.pacote.versao)),
                escolhida: self.acao == *operacao,
            })
            .collect()
    }

    /// A confirmação da ação escolhida na manutenção.
    pub fn confirmacao(&self) -> Confirmacao {
        let (titulo, texto, aviso, rotulo_botao) = textos_confirmacao(self.acao);
        let desinstalar = self.acao == Operacao::Desinstalar;
        Confirmacao {
            titulo,
            texto,
            nota: self.nota_da_atualizacao(),
            aviso,
            aviso_verde: desinstalar,
            rotulo_botao,
            estilo: if desinstalar {
                Estilo::Perigo
            } else {
                Estilo::Primario
            },
            apagar: desinstalar.then_some(ApagarConfig {
                marcado: self.apagar_config,
                texto: TEXTO_APAGAR_CONFIG,
                nota: NOTA_APAGAR_CONFIG,
            }),
        }
    }

    /// A nota da atualização sobre os componentes opcionais: o que a instalação tem e este pacote não
    /// traz (fica no disco, I2), e o que o pacote traz e a instalação não tem (não entra sozinho; a
    /// nota manda desinstalar e instalar de novo, I4). Sem a lista de componentes instalados, não diz nada.
    fn nota_da_atualizacao(&self) -> String {
        let Some(instalada) = self.dados.instalacao.as_ref() else {
            return String::new();
        };
        if self.acao != Operacao::Atualizar || instalada.componentes.is_empty() {
            return String::new();
        }
        let mut linhas: Vec<&str> = Vec::new();
        for id in [
            COMPONENTE_ACERVO,
            COMPONENTE_OBJETOS,
            COMPONENTE_EXTRA,
            COMPONENTE_CYCLES,
        ] {
            let no_pacote = self.componente_disponivel(id);
            let na_instalacao = instalada.componentes.iter().any(|c| c == id);
            if na_instalacao && !no_pacote {
                linhas.push(texto_de_componente_mantido(id));
            } else if no_pacote && !na_instalacao {
                linhas.push(texto_de_componente_novo(id));
            }
        }
        linhas.join("\n")
    }

    /// A tela de andamento; `None` quando nenhuma operação está em curso.
    pub fn andamento(&self) -> Option<AndamentoVista> {
        let execucao = self.execucao.as_ref()?;
        let n = execucao.etapas.len();
        let fracao = execucao.fracao;
        let concluido = fracao >= 1.0;
        let atual = if n == 0 {
            0
        } else {
            ((fracao * n as f32).floor() as usize).min(n - 1)
        };
        let etapas = execucao
            .etapas
            .iter()
            .enumerate()
            .map(|(i, nome)| EtapaVista {
                nome,
                situacao: if concluido || i < atual {
                    Situacao::Feita
                } else if i == atual {
                    Situacao::Agora
                } else {
                    Situacao::Depois
                },
            })
            .collect();
        let tem_dicas = matches!(execucao.operacao, Operacao::Instalar | Operacao::Atualizar);
        Some(AndamentoVista {
            rotulo: rotulo(execucao.operacao),
            percentual: (fracao * 100.0).floor() as u8,
            etapas,
            etapa_atual: if concluido {
                "Finalizando…".to_string()
            } else {
                execucao
                    .etapas
                    .get(atual)
                    .map_or_else(String::new, |nome| format!("{nome}…"))
            },
            dica: tem_dicas.then(|| DICAS[self.dica]),
            cancelando: execucao.cancelando,
        })
    }

    /// A tela de conclusão, com o texto da última operação.
    pub fn fim(&self) -> Fim {
        let operacao = self.ultima_operacao.unwrap_or(Operacao::Instalar);
        let (titulo, texto) = texto_fim(operacao);
        let pode_abrir = self.pode_abrir_programa();
        Fim {
            titulo,
            texto,
            lembrete_mouse: (operacao == Operacao::Instalar).then_some(TEXTO_LEMBRETE_MOUSE),
            pode_abrir,
            abrir_marcado: pode_abrir && self.abrir_programa,
        }
    }

    // ----- regras internas -----

    fn comecar_habilitado(&self) -> bool {
        self.dados.computador.windows_64 && self.cabe_minimo()
    }

    fn instalar_habilitado(&self) -> bool {
        !self.em_curso() && !self.pasta().as_os_str().is_empty() && self.cabe()
    }

    fn pode_tentar_de_novo(&self) -> bool {
        (self.ultimo_pedido.is_some() || self.falha_na_abertura()) && !self.em_curso()
    }

    /// A tela de erro veio da abertura (recuperação, pacote, pedido sem instalação). Não há
    /// operação para repetir: "Tentar de novo" refaz a abertura, na janela (ver `telas`).
    pub fn falha_na_abertura(&self) -> bool {
        self.tela == Tela::Erro && self.ultimo_pedido.is_none() && self.erro.is_some()
    }

    /// Título e texto da tela de erro, conforme o tipo da falha e a operação que falhou (I9).
    pub fn texto_do_erro(&self) -> (&'static str, &'static str) {
        let Some(erro) = &self.erro else {
            return ("", "");
        };
        match erro.codigo {
            Codigo::Recuperacao => (
                "Não foi possível terminar a operação anterior",
                "Uma operação anterior foi interrompida e não pôde ser desfeita. Parte dos arquivos pode ter ficado pela metade. Tente de novo; se continuar, feche o instalador e tente outra vez depois.",
            ),
            Codigo::Windows => (
                "O Windows não concluiu o pedido",
                "O Windows recusou ou interrompeu a ação, por exemplo a permissão de administrador. Veja os detalhes abaixo.",
            ),
            Codigo::PacoteAusente => (
                "O programa não está neste instalador",
                "Este instalador não tem o programa dentro. Use o instalador completo, ou o pacote indicado nos detalhes.",
            ),
            Codigo::PastaOcupada | Codigo::ProgramaEmUso => (
                "A pasta ou o programa está em uso",
                "Feche o Axiordos Arq e outros programas que usem a pasta, e tente de novo.",
            ),
            _ => match self.ultima_operacao {
                Some(Operacao::Instalar) => (
                    "A instalação não terminou",
                    "Não foi possível gravar na pasta escolhida. Nada ficou pela metade: o instalador desfez o que tinha copiado.",
                ),
                Some(Operacao::Atualizar) => (
                    "A atualização não terminou",
                    "O instalador desfez o que tinha copiado. Veja os detalhes abaixo.",
                ),
                Some(Operacao::Reparar) => (
                    "O reparo não terminou",
                    "O instalador desfez o que tinha copiado. Veja os detalhes abaixo.",
                ),
                Some(Operacao::Desinstalar) => (
                    "A desinstalação não terminou",
                    "Nem tudo foi removido. Veja os detalhes abaixo e tente de novo.",
                ),
                None => (
                    "Não foi possível continuar",
                    "Veja os detalhes abaixo. Tente de novo ou feche o instalador.",
                ),
            },
        }
    }

    fn pode_abrir_programa(&self) -> bool {
        matches!(
            self.ultima_operacao,
            Some(Operacao::Instalar | Operacao::Atualizar)
        )
    }

    /// Pasta a abrir ao concluir, quando a caixa "Abrir agora" está marcada.
    fn destino_abrir(&self) -> Option<PathBuf> {
        if self.abrir_programa && self.pode_abrir_programa() {
            self.ultimo_pedido
                .as_ref()
                .and_then(Comando::pasta)
                .map(Path::to_path_buf)
        } else {
            None
        }
    }

    fn atualizacao_disponivel(&self) -> bool {
        self.dados
            .instalacao
            .as_ref()
            .is_some_and(|i| versao_mais_nova(&self.dados.pacote.versao, &i.versao))
    }

    fn acoes_disponiveis(&self) -> Vec<Operacao> {
        let mut disponiveis = Vec::new();
        if self.atualizacao_disponivel() {
            disponiveis.push(Operacao::Atualizar);
        }
        disponiveis.push(Operacao::Reparar);
        disponiveis.push(Operacao::Desinstalar);
        disponiveis
    }

    fn acervo_disponivel(&self) -> bool {
        self.componente_disponivel(COMPONENTE_ACERVO)
    }

    /// Se o pacote traz o componente opcional `id`.
    fn componente_disponivel(&self, id: &str) -> bool {
        self.dados.pacote.componentes.iter().any(|c| c.id == id)
    }

    fn modelos_do_componente(&self, id: &str) -> u32 {
        self.dados
            .pacote
            .componentes
            .iter()
            .find(|c| c.id == id)
            .map_or(0, |c| c.modelos)
    }

    fn cycles_disponivel(&self) -> bool {
        self.dados
            .pacote
            .componentes
            .iter()
            .any(|c| c.id == COMPONENTE_CYCLES)
    }

    fn tamanho_do_componente(&self, id: &str) -> u64 {
        self.dados
            .pacote
            .componentes
            .iter()
            .find(|c| c.id == id)
            .map_or(0, |c| c.tamanho)
    }

    /// O espaço que a instalação pede: o programa, os componentes opcionais escolhidos,
    /// a cópia do instalador (`manutencao.exe`) e a margem.
    fn espaco_necessario(&self) -> u64 {
        let usados = self
            .dados
            .pacote
            .componentes
            .iter()
            .filter(|c| {
                c.id == COMPONENTE_OBRIGATORIO
                    || (c.id == COMPONENTE_ACERVO
                        && self.opcoes.acervo
                        && self.modo == Modo::Instalar)
                    || (c.id == COMPONENTE_OBJETOS
                        && self.opcoes.objetos
                        && self.modo == Modo::Instalar)
                    || (c.id == COMPONENTE_EXTRA
                        && self.opcoes.extra
                        && self.modo == Modo::Instalar)
                    || (c.id == COMPONENTE_CYCLES
                        && self.opcoes.cycles
                        && self.modo == Modo::Instalar)
            })
            .fold(0u64, |soma, c| soma.saturating_add(c.tamanho));
        usados
            .saturating_add(self.dados.pacote.tamanho_instalador)
            .saturating_add(MARGEM_DE_ESPACO)
    }

    /// O espaço mínimo obrigatório (o programa, a cópia `manutencao.exe` e a margem, sem opcionais).
    fn espaco_minimo_obrigatorio(&self) -> u64 {
        self.tamanho_do_componente(COMPONENTE_OBRIGATORIO)
            .saturating_add(self.dados.pacote.tamanho_instalador)
            .saturating_add(MARGEM_DE_ESPACO)
    }

    fn cabe(&self) -> bool {
        self.dados.computador.espaco_livre >= self.espaco_necessario()
    }

    fn cabe_minimo(&self) -> bool {
        self.dados.computador.espaco_livre >= self.espaco_minimo_obrigatorio()
    }

    fn alternar_opcao(&mut self, opcao: Opcao) {
        match opcao {
            Opcao::Atalho => self.opcoes.atalho = !self.opcoes.atalho,
            Opcao::AbrirAxarq => self.opcoes.abrir_axarq = !self.opcoes.abrir_axarq,
            Opcao::Acervo => {
                if self.acervo_disponivel() {
                    self.opcoes.acervo = !self.opcoes.acervo;
                }
            }
            Opcao::Objetos => {
                if self.componente_disponivel(COMPONENTE_OBJETOS) {
                    self.opcoes.objetos = !self.opcoes.objetos;
                }
            }
            Opcao::Extra => {
                if self.componente_disponivel(COMPONENTE_EXTRA) {
                    self.opcoes.extra = !self.opcoes.extra;
                }
            }
            Opcao::Cycles => {
                if self.cycles_disponivel() {
                    self.opcoes.cycles = !self.opcoes.cycles;
                }
            }
        }
    }

    fn pedido_instalar(&self) -> PedidoInstalar {
        let mut componentes_opcionais = Vec::new();
        let acervo = self.acervo_disponivel();
        let objetos = self.componente_disponivel(COMPONENTE_OBJETOS);
        let extra = self.componente_disponivel(COMPONENTE_EXTRA);
        let cycles = self.cycles_disponivel();
        if acervo && self.opcoes.acervo {
            componentes_opcionais.push(COMPONENTE_ACERVO.to_string());
        }
        if objetos && self.opcoes.objetos {
            componentes_opcionais.push(COMPONENTE_OBJETOS.to_string());
        }
        if extra && self.opcoes.extra {
            componentes_opcionais.push(COMPONENTE_EXTRA.to_string());
        }
        if cycles && self.opcoes.cycles {
            componentes_opcionais.push(COMPONENTE_CYCLES.to_string());
        }
        // "Todos" só quando cada opcional disponível está marcado.
        let todos_componentes = (acervo || objetos || extra || cycles)
            && (!acervo || self.opcoes.acervo)
            && (!objetos || self.opcoes.objetos)
            && (!extra || self.opcoes.extra)
            && (!cycles || self.opcoes.cycles);
        PedidoInstalar {
            pasta: self.pasta(),
            escopo: self.escopo,
            todos_componentes,
            componentes_opcionais,
            atalho_area: self.opcoes.atalho,
            associar: self.opcoes.abrir_axarq,
        }
    }

    /// O comando da ação escolhida na manutenção. Atualizar mantém os componentes já instalados.
    fn comando_de_manutencao(&self) -> Option<Comando> {
        let pasta = self.pasta();
        match self.acao {
            Operacao::Atualizar => Some(Comando::Atualizar(PedidoAtualizar {
                pasta,
                todos_componentes: false,
                adicionar_componentes: Vec::new(),
                remover_componentes: Vec::new(),
            })),
            Operacao::Reparar => Some(Comando::Reparar(PedidoReparar { pasta })),
            Operacao::Desinstalar => Some(Comando::Desinstalar(PedidoDesinstalar {
                pasta,
                apagar_config: self.apagar_config,
            })),
            Operacao::Instalar => None,
        }
    }

    /// Começa a operação: vai para o andamento e guarda o pedido para "Tentar de novo".
    fn iniciar(&mut self, comando: Comando) -> Option<Comando> {
        let operacao = comando.operacao()?;
        if self.em_curso() {
            return None;
        }
        self.execucao = Some(Execucao {
            operacao,
            etapas: etapas_de(&comando),
            fracao: 0.0,
            cancelando: false,
        });
        self.ultimo_pedido = Some(comando.clone());
        self.ultima_operacao = Some(operacao);
        self.relatorio = None;
        self.erro = None;
        self.dica = 0;
        self.tela = Tela::Andamento;
        Some(comando)
    }

    /// Pede o cancelamento e volta para a Local (instalação) ou para a manutenção. A operação
    /// só acaba de verdade quando o motor devolve o evento final.
    fn cancelar(&mut self) -> Option<Comando> {
        let execucao = self.execucao.as_mut()?;
        execucao.cancelando = true;
        self.tela = self.tela_de_volta();
        Some(Comando::CancelarOperacao)
    }

    fn tela_de_volta(&self) -> Tela {
        match self.modo {
            Modo::Instalar => Tela::Local,
            Modo::Manutencao => Tela::Manutencao,
        }
    }

    fn trocar_escopo_se_preciso(&mut self, escopo: Escopo) {
        if self.escopo != escopo {
            self.escopo = escopo;
            self.pasta_escolhida = None;
        }
    }
}

/// Monta um botão da barra de baixo.
fn botao(gesto: Gesto, rotulo: &'static str, habilitado: bool, estilo: Estilo) -> BotaoVista {
    BotaoVista {
        gesto,
        rotulo,
        habilitado,
        estilo,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;
    const TODOS: &str = r"C:\Program Files\Axiordos\Arq";
    const SO_MIM: &str = r"C:\Users\ana\AppData\Local\Programs\Axiordos\Arq";
    const INSTALADA: &str = r"D:\Arq";

    /// Entrada com o programa de 100 MB e, se `cycles`, o motor de 400 MB.
    fn entrada(livre: u64, instalada: Option<&str>, cycles: bool) -> Entrada {
        let mut componentes = vec![ComponentePacote {
            id: "programa".into(),
            tamanho: 100 * MB,
            modelos: 0,
        }];
        if cycles {
            componentes.push(ComponentePacote {
                id: "cycles".into(),
                tamanho: 400 * MB,
                modelos: 0,
            });
        }
        Entrada {
            computador: Computador {
                versao_windows: "Windows 11 (25H2)".into(),
                windows_64: true,
                placa: Some("NVIDIA RTX 4060".into()),
                placa_atende: true,
                espaco_livre: livre,
            },
            pacote: PacoteInfo {
                versao: "1.2.0".into(),
                componentes,
                tamanho_instalador: 0,
                leitor_de_revit: false,
            },
            instalacao: instalada.map(|v| InstalacaoAtual {
                versao: v.into(),
                pasta: PathBuf::from(INSTALADA),
                escopo: Escopo::SoParaMim,
                componentes: Vec::new(),
            }),
            pasta_todos: PathBuf::from(TODOS),
            pasta_so_mim: PathBuf::from(SO_MIM),
        }
    }

    fn relatorio() -> Relatorio {
        Relatorio {
            mensagem: "ok".into(),
            pasta: PathBuf::from(TODOS),
            versao: "1.2.0".into(),
            arquivos: 3,
            avisos: Vec::new(),
            registro_de_eventos: PathBuf::from("registro.log"),
        }
    }

    /// Instalação nova, com espaço e com o aceite dado, na tela Local.
    fn ate_local(livre: u64, cycles: bool) -> Fluxo {
        let mut f = Fluxo::novo(entrada(livre, None, cycles));
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);
        assert_eq!(f.tela(), Tela::Local);
        f
    }

    fn opcao(f: &Fluxo, o: Opcao) -> OpcaoVista {
        f.opcoes()
            .into_iter()
            .find(|v| v.opcao == o)
            .expect("opção")
    }

    /// Manutenção com a instalação na versão `instalada`, já na confirmação da ação `acao`.
    fn manutencao_confirmando(instalada: &str, acao: Operacao) -> Fluxo {
        let mut f = Fluxo::novo(entrada(10 * GB, Some(instalada), false));
        f.acionar(Gesto::EscolherAcao(acao));
        f.acionar(Gesto::Continuar);
        assert_eq!(f.tela(), Tela::Confirmar);
        f
    }

    /// Uma atualização com a instalação de `componentes` e o pacote de `com_biblioteca`, sem o extra
    /// quando `sem_extra`.
    fn atualizacao_com_componentes(componentes: &[&str], sem_extra: bool) -> Fluxo {
        let mut dados = com_biblioteca(150);
        if sem_extra {
            dados
                .pacote
                .componentes
                .retain(|c| c.id != COMPONENTE_EXTRA);
        }
        dados.instalacao = Some(InstalacaoAtual {
            versao: "1.0.0".into(),
            pasta: PathBuf::from(INSTALADA),
            escopo: Escopo::SoParaMim,
            componentes: componentes.iter().map(|c| c.to_string()).collect(),
        });
        let mut f = Fluxo::novo(dados);
        f.acionar(Gesto::EscolherAcao(Operacao::Atualizar));
        f.acionar(Gesto::Continuar);
        assert_eq!(f.tela(), Tela::Confirmar);
        f
    }

    #[test]
    fn atualizar_sem_um_componente_instalado_diz_que_ele_continua() {
        // A instalação tem o extra e o pacote não o traz: a tela diz que os modelos que ela já tem continuam.
        let f = atualizacao_com_componentes(
            &[COMPONENTE_OBRIGATORIO, COMPONENTE_OBJETOS, COMPONENTE_EXTRA],
            true,
        );
        let nota = f.confirmacao().nota;
        assert!(
            nota.contains(
                "Este instalador não traz os modelos extras; os que você já tem continuam."
            ),
            "{nota}"
        );
        assert!(!nota.contains("Modificar"), "{nota}");
    }

    #[test]
    fn rodape_dos_creditos_cita_cycles_licencas_so_com_o_motor() {
        // Sem o motor, o rodapé é o de sempre.
        let mut sem = Fluxo::novo(entrada(10 * GB, None, false));
        sem.acionar(Gesto::Comecar);
        sem.acionar(Gesto::MostrarCreditos);
        assert_eq!(sem.rodape(), TEXTO_RODAPE_CREDITOS);

        // No pacote, o rodapé cita a pasta das licenças da foto final.
        let mut com = Fluxo::novo(entrada(10 * GB, None, true));
        com.acionar(Gesto::Comecar);
        com.acionar(Gesto::MostrarCreditos);
        assert_eq!(com.rodape(), TEXTO_RODAPE_CREDITOS_DA_FOTO_FINAL);
        assert!(com.rodape().contains("cycles/licencas"));

        // Só na instalação (o pacote novo não traz o motor): o motor conta, e os créditos dele saem.
        let mut dados = entrada(10 * GB, None, false);
        dados.instalacao = Some(InstalacaoAtual {
            versao: "1.0.0".into(),
            pasta: PathBuf::from(INSTALADA),
            escopo: Escopo::SoParaMim,
            componentes: vec![COMPONENTE_CYCLES.into()],
        });
        assert!(tem_motor_da_foto_final(&dados));
        assert!(creditos_para(&dados).iter().any(|c| c.nome == "Cycles"));
    }

    #[test]
    fn nota_da_atualizacao_conta_o_motor_nos_dois_sentidos() {
        // O pacote traz o motor e a instalação não tem: a nota manda desinstalar e instalar de novo.
        let mut dados = entrada(10 * GB, None, true);
        dados.instalacao = Some(InstalacaoAtual {
            versao: "1.0.0".into(),
            pasta: PathBuf::from(INSTALADA),
            escopo: Escopo::SoParaMim,
            componentes: vec![COMPONENTE_OBRIGATORIO.into()],
        });
        let mut novo = Fluxo::novo(dados);
        novo.acionar(Gesto::EscolherAcao(Operacao::Atualizar));
        novo.acionar(Gesto::Continuar);
        let nota = novo.confirmacao().nota;
        assert!(
            nota.contains(texto_de_componente_novo(COMPONENTE_CYCLES)),
            "{nota}"
        );

        // A instalação tem o motor e o pacote não traz: ele continua, e a nota diz isso.
        let mut dados = entrada(10 * GB, None, false);
        dados.instalacao = Some(InstalacaoAtual {
            versao: "1.0.0".into(),
            pasta: PathBuf::from(INSTALADA),
            escopo: Escopo::SoParaMim,
            componentes: vec![COMPONENTE_OBRIGATORIO.into(), COMPONENTE_CYCLES.into()],
        });
        let mut mantido = Fluxo::novo(dados);
        mantido.acionar(Gesto::EscolherAcao(Operacao::Atualizar));
        mantido.acionar(Gesto::Continuar);
        let nota = mantido.confirmacao().nota;
        assert!(
            nota.contains(texto_de_componente_mantido(COMPONENTE_CYCLES)),
            "{nota}"
        );
    }

    #[test]
    fn aviso_do_motor_novo_tem_o_texto_proprio() {
        assert_eq!(
            texto_de_componente_novo(COMPONENTE_CYCLES),
            "Esta versão traz o motor de render final (Cycles), que não está instalado. Para incluí-lo, desinstale e instale de novo com ele marcado; seus projetos não são apagados."
        );
    }

    #[test]
    fn aviso_de_componente_novo_serve_para_qualquer_componente() {
        // O texto vale também para quem recusou o componente na instalação, e para o acervo de materiais.
        for id in [COMPONENTE_OBJETOS, COMPONENTE_EXTRA, COMPONENTE_ACERVO] {
            let texto = texto_de_componente_novo(id);
            assert!(texto.contains("que você não tem"), "{texto}");
            assert!(texto.contains("desinstale e instale de novo"), "{texto}");
            assert!(
                texto.ends_with("seus projetos não são apagados."),
                "{texto}"
            );
            assert!(!texto.contains("Modificar"), "{texto}");
        }
        assert!(
            texto_de_componente_novo(COMPONENTE_ACERVO)
                .contains("Para incluí-lo, desinstale e instale de novo;"),
        );
    }

    #[test]
    fn atualizar_com_componente_novo_do_pacote_avisa_e_nao_inclui_sozinho() {
        // A instalação não tem objetos nem extra, e o pacote traz os dois: a tela diz como incluir,
        // e a atualização não põe nenhum deles no pedido.
        let mut f = atualizacao_com_componentes(&[COMPONENTE_OBRIGATORIO], false);
        let nota = f.confirmacao().nota;
        assert!(
            nota.contains(
                "Este instalador traz objetos 3D que você não tem. Para incluí-los, desinstale e instale de novo; seus projetos não são apagados."
            ),
            "{nota}"
        );
        assert!(
            nota.contains(
                "Este instalador traz modelos extras que você não tem. Para incluí-los, desinstale e instale de novo; seus projetos não são apagados."
            ),
            "{nota}"
        );
        assert!(!nota.contains("Modificar"), "{nota}");
        let Some(Comando::Atualizar(pedido)) = f.acionar(Gesto::Confirmar) else {
            panic!("a atualização devia sair");
        };
        assert!(pedido.adicionar_componentes.is_empty());
        assert!(!pedido.todos_componentes);
    }

    #[test]
    fn sem_a_lista_de_componentes_instalados_a_atualizacao_nao_tem_nota() {
        // Registro do Windows sem `instalacao.json`: não se sabe o que está instalado, então não se diz nada.
        let f = manutencao_confirmando("1.0.0", Operacao::Atualizar);
        assert!(f.confirmacao().nota.is_empty());
    }

    #[test]
    fn instalar_comeca_nas_boasvindas_com_cinco_passos() {
        let f = Fluxo::novo(entrada(10 * GB, None, true));
        assert_eq!(f.modo(), Modo::Instalar);
        assert_eq!(f.tela(), Tela::Boasvindas);
        assert_eq!(f.titulo(), "Bem-vindo ao Axiordos Arq");
        assert_eq!(f.rodape(), "Windows 10 ou 11, 64 bits");
        let nomes: Vec<&str> = f.passos().iter().map(|p| p.nome).collect();
        assert_eq!(
            nomes,
            ["Boas-vindas", "Licença", "Local", "Instalação", "Pronto"]
        );
        assert_eq!(f.passos()[0].numero, "01");
        assert_eq!(f.passos()[0].situacao, Situacao::Agora);
        assert_eq!(f.passos()[1].situacao, Situacao::Depois);
    }

    #[test]
    fn comecar_bloqueado_sem_espaco() {
        let mut f = Fluxo::novo(entrada(10 * MB, None, true));
        assert_eq!(f.acionar(Gesto::Comecar), None);
        assert_eq!(f.tela(), Tela::Boasvindas);
        let espaco = &f.requisitos()[2];
        assert!(!espaco.atende);
        assert!(espaco.critico);
        assert_eq!(espaco.valor, "10 MB de 164 MB");
        let comecar = f.botoes().into_iter().find(|b| b.gesto == Gesto::Comecar);
        assert_eq!(comecar.map(|b| b.habilitado), Some(false));
    }

    #[test]
    fn comecar_bloqueado_sem_64_bits() {
        let mut dados = entrada(10 * GB, None, true);
        dados.computador.windows_64 = false;
        let mut f = Fluxo::novo(dados);
        assert!(!f.requisitos()[0].atende);
        assert!(f.requisitos()[0].critico);
        assert_eq!(f.acionar(Gesto::Comecar), None);
        assert_eq!(f.tela(), Tela::Boasvindas);
    }

    #[test]
    fn placa_fraca_mostra_aviso_mas_nao_bloqueia() {
        let mut dados = entrada(10 * GB, None, true);
        dados.computador.placa_atende = false;
        dados.computador.placa = None;
        let mut f = Fluxo::novo(dados);
        assert!(!f.requisitos()[1].atende);
        assert!(!f.requisitos()[1].critico);
        assert_eq!(f.requisitos()[1].valor, "não encontrada");
        assert_eq!(f.acionar(Gesto::Comecar), None);
        assert_eq!(f.tela(), Tela::Licenca);
    }

    #[test]
    fn licenca_so_avanca_com_aceite() {
        let mut f = Fluxo::novo(entrada(10 * GB, None, true));
        f.acionar(Gesto::Comecar);
        assert_eq!(f.tela(), Tela::Licenca);
        assert_eq!(f.acionar(Gesto::Avancar), None);
        assert_eq!(f.tela(), Tela::Licenca);
        let avancar = f.botoes().into_iter().find(|b| b.gesto == Gesto::Avancar);
        assert_eq!(avancar.map(|b| b.habilitado), Some(false));
        f.acionar(Gesto::AlternarAceite);
        assert!(f.aceite());
        f.acionar(Gesto::Avancar);
        assert_eq!(f.tela(), Tela::Local);
    }

    #[test]
    fn licenca_voltar_e_abas() {
        let mut f = Fluxo::novo(entrada(10 * GB, None, true));
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::MostrarCreditos);
        assert_eq!(f.aba(), Aba::Creditos);
        // Esta entrada tem o motor (`cycles`): o rodapé cita a pasta das licenças dele.
        assert_eq!(f.rodape(), TEXTO_RODAPE_CREDITOS_DA_FOTO_FINAL);
        f.acionar(Gesto::MostrarContrato);
        assert_eq!(f.aba(), Aba::Contrato);
        assert_eq!(f.rodape(), "");
        f.acionar(Gesto::Voltar);
        assert_eq!(f.tela(), Tela::Boasvindas);
    }

    #[test]
    fn creditos_tem_os_do_desenho_e_do_acervo() {
        // Confere a lista de dados; a tela mostra todos (a captura `03-licenca-creditos` confere).
        assert_eq!(CREDITOS.len(), 15);
        // Os objetos de Sweet Home 3D / BlendSwap (CC0, 61 do pacote de objetos) são creditados no fim do acervo.
        assert_eq!(CREDITOS[14].nome, "Sweet Home 3D / BlendSwap");
        assert_eq!(CREDITOS[14].licenca, "CC0-1.0");
        assert_eq!(CREDITOS[0].nome, "Slint");
        assert_eq!(CREDITOS[2].nome, "acadrust");
        assert_eq!(CREDITOS[3].nome, "ifc-lite");
        assert_eq!(CREDITOS[3].licenca, "MPL-2.0");
        assert_eq!(CREDITOS[4].nome, "ufbx");
        assert_eq!(CREDITOS[4].licenca, "MIT ou Unlicense");
        assert_eq!(CREDITOS[5].nome, "cavalier_contours");
        assert_eq!(CREDITOS[5].licenca, "MIT ou Apache-2.0");
        assert_eq!(CREDITOS[6].nome, "serde_json");
        assert_eq!(CREDITOS[7].nome, "OpenSKP");
        assert_eq!(CREDITOS[7].licenca, "MIT");
        // O SketchCraft (MIT) entra logo depois da OpenSKP: o corte 3D tem a licença no pacote do programa (R9).
        assert_eq!(CREDITOS[8].nome, "SketchCraft");
        assert_eq!(CREDITOS[8].licenca, "MIT");
        // A manifold-rust (Apache-2.0, União de peças com curvas e furos) entra logo depois do SketchCraft.
        assert_eq!(CREDITOS[9].nome, "manifold-rust");
        assert_eq!(CREDITOS[9].licenca, "Apache-2.0");
        // A bin-packing (MIT, Plano de corte com menos chapas) entra logo depois da manifold-rust.
        assert_eq!(CREDITOS[10].nome, "bin-packing");
        assert_eq!(CREDITOS[10].uso, "Plano de corte com menos chapas");
        assert_eq!(CREDITOS[10].licenca, "MIT");
        assert_eq!(CREDITOS[11].nome, "Poly Haven");
        assert_eq!(CREDITOS[11].licenca, "CC0-1.0");
        assert_eq!(CREDITOS[12].nome, "ambientCG");
        assert_eq!(CREDITOS[12].licenca, "CC0-1.0");
        assert_eq!(CREDITOS[13].nome, "Physically Based");
        assert_eq!(CREDITOS[13].licenca, "CC0-1.0");
        // Cycles e Open Image Denoise só com o componente (`creditos_da_foto_final_*`): fora da lista fixa.
        assert!(
            CREDITOS
                .iter()
                .all(|c| c.nome != "Cycles" && c.nome != "Open Image Denoise")
        );
    }

    #[test]
    fn credito_do_extra_so_aparece_com_os_modelos_extras() {
        // A CC BY 4.0 pede a citação do autor: o crédito entra quando os modelos extras estão no
        // pacote ou na instalação (e ficam no disco), e não antes.
        let sem = entrada(10 * GB, None, false);
        assert_eq!(creditos_para(&sem).len(), CREDITOS.len());
        assert!(
            creditos_para(&sem)
                .iter()
                .all(|c| c.nome != CREDITO_EXTRA.nome)
        );

        let mut com_pacote = entrada(10 * GB, None, false);
        com_pacote.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_EXTRA.into(),
            tamanho: 50 * MB,
            modelos: 75,
        });
        let lista = creditos_para(&com_pacote);
        assert_eq!(lista.len(), CREDITOS.len() + 1);
        assert_eq!(lista.last(), Some(&CREDITO_EXTRA));

        let mut instalado = entrada(10 * GB, Some("1.0.0"), false);
        instalado.instalacao.as_mut().unwrap().componentes = vec![COMPONENTE_EXTRA.into()];
        assert_eq!(creditos_para(&instalado).last(), Some(&CREDITO_EXTRA));

        assert_eq!(CREDITO_EXTRA.nome, "Amazon Berkeley Objects");
        assert_eq!(
            CREDITO_EXTRA.uso,
            "Modelos extras, adaptados (© Amazon.com)"
        );
        assert_eq!(CREDITO_EXTRA.licenca, "CC BY 4.0");
    }

    #[test]
    fn creditos_da_foto_final_so_aparecem_com_o_componente_cycles() {
        // Sem o motor no pacote nem na instalação, nenhum dos seis créditos da foto final aparece.
        let sem = entrada(10 * GB, None, false);
        assert!(
            creditos_para(&sem)
                .iter()
                .all(|c| c.nome != "Cycles" && c.nome != "libtiff")
        );

        // No pacote: os seis entram depois dos fixos.
        let no_pacote = entrada(10 * GB, None, true);
        let lista = creditos_para(&no_pacote);
        assert_eq!(lista.len(), CREDITOS.len() + CREDITOS_DA_FOTO_FINAL.len());
        assert_eq!(&lista[CREDITOS.len()..], &CREDITOS_DA_FOTO_FINAL);

        // Só na instalação (o pacote novo não traz o motor): aparecem do mesmo jeito.
        let mut instalado = entrada(10 * GB, Some("1.0.0"), false);
        instalado.instalacao.as_mut().unwrap().componentes = vec![COMPONENTE_CYCLES.into()];
        assert_eq!(
            &creditos_para(&instalado)[CREDITOS.len()..],
            &CREDITOS_DA_FOTO_FINAL
        );
    }

    #[test]
    fn creditos_da_foto_final_vem_antes_do_extra_e_depois_do_revit() {
        let mut dados = entrada(10 * GB, None, true);
        dados.pacote.leitor_de_revit = true;
        dados.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_EXTRA.into(),
            tamanho: 50 * MB,
            modelos: 75,
        });
        let lista = creditos_para(&dados);
        let fim_fixos = CREDITOS.len() + CREDITOS_DO_REVIT.len();
        assert_eq!(&lista[CREDITOS.len()..fim_fixos], &CREDITOS_DO_REVIT);
        assert_eq!(
            &lista[fim_fixos..fim_fixos + CREDITOS_DA_FOTO_FINAL.len()],
            &CREDITOS_DA_FOTO_FINAL
        );
        assert_eq!(lista.len(), fim_fixos + CREDITOS_DA_FOTO_FINAL.len() + 1);
        assert_eq!(lista.last(), Some(&CREDITO_EXTRA));
    }

    #[test]
    fn creditos_do_revit_so_aparecem_com_o_leitor_no_programa() {
        let mut dados = entrada(10 * GB, None, false);
        assert_eq!(creditos_para(&dados), CREDITOS);
        dados.pacote.leitor_de_revit = true;
        let lista = creditos_para(&dados);
        assert_eq!(lista[CREDITOS.len()..], CREDITOS_DO_REVIT);
        assert!(
            lista
                .iter()
                .any(|c| c.nome == "rvt" && c.licenca == "Apache-2.0")
        );
    }

    #[test]
    fn acervo_vem_marcado_por_padrao_e_entra_no_espaco_e_no_pedido() {
        let mut dados = entrada(10 * GB, None, true);
        dados.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_ACERVO.into(),
            tamanho: 535 * MB,
            modelos: 0,
        });
        let mut f = Fluxo::novo(dados);
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);

        let acervo = opcao(&f, Opcao::Acervo);
        assert!(acervo.disponivel);
        assert!(acervo.ligado);
        assert_eq!(acervo.nota, "OPCIONAL · 535 MB");
        assert_eq!(
            f.espaco_necessario(),
            100 * MB + 535 * MB + MARGEM_DE_ESPACO
        );

        // Instalando no padrão (acervo marcado, cycles desmarcado):
        let mut f_padrao = f.clone();
        let Some(Comando::Instalar(pedido)) = f_padrao.acionar(Gesto::Instalar) else {
            panic!("esperava Instalar");
        };
        assert!(!pedido.todos_componentes);
        assert_eq!(pedido.componentes_opcionais, vec!["acervo".to_string()]);
        let etapas: Vec<&str> = f_padrao
            .andamento()
            .expect("andamento")
            .etapas
            .iter()
            .map(|e| e.nome)
            .collect();
        assert!(etapas.contains(&"Instalando o acervo de materiais"));
        assert!(!etapas.contains(&"Instalando o motor de render final"));

        // Desmarcando o acervo, o espaço necessário cai e ele sai do pedido.
        f.acionar(Gesto::AlternarOpcao(Opcao::Acervo));
        assert!(!opcao(&f, Opcao::Acervo).ligado);
        assert_eq!(f.espaco_necessario(), 100 * MB + MARGEM_DE_ESPACO);
        let Some(Comando::Instalar(sem_acervo)) = f.acionar(Gesto::Instalar) else {
            panic!("esperava Instalar");
        };
        assert!(!sem_acervo.todos_componentes);
        assert!(sem_acervo.componentes_opcionais.is_empty());
    }

    #[test]
    fn acervo_ausente_no_pacote_fica_desabilitado() {
        let mut f = ate_local(10 * GB, false);
        let acervo = opcao(&f, Opcao::Acervo);
        assert!(!acervo.disponivel);
        assert!(!acervo.ligado);
        assert_eq!(acervo.nota, NOTA_ACERVO_INDISPONIVEL);
        f.acionar(Gesto::AlternarOpcao(Opcao::Acervo));
        assert!(!opcao(&f, Opcao::Acervo).ligado);
    }

    #[test]
    fn escopo_troca_a_pasta_sugerida() {
        let mut f = ate_local(10 * GB, true);
        assert_eq!(f.escopo(), Escopo::TodosUsuarios);
        assert_eq!(f.pasta(), PathBuf::from(TODOS));
        assert_eq!(f.acionar(Gesto::EscolherEscopo(Escopo::SoParaMim)), None);
        assert_eq!(f.pasta(), PathBuf::from(SO_MIM));
        assert_eq!(f.escopo(), Escopo::SoParaMim);
    }

    #[test]
    fn pasta_escolhida_vale_ate_trocar_o_escopo() {
        let mut f = ate_local(10 * GB, true);
        assert_eq!(f.acionar(Gesto::AlterarPasta), Some(Comando::EscolherPasta));
        f.definir_pasta(PathBuf::from(r"E:\Arq"));
        assert_eq!(f.pasta(), PathBuf::from(r"E:\Arq"));
        f.acionar(Gesto::EscolherEscopo(Escopo::SoParaMim));
        assert_eq!(f.pasta(), PathBuf::from(SO_MIM));
    }

    #[test]
    fn pasta_vazia_e_ignorada() {
        let mut f = ate_local(10 * GB, true);
        f.definir_pasta(PathBuf::new());
        assert_eq!(f.pasta(), PathBuf::from(TODOS));
    }

    #[test]
    fn espaco_medido_na_pasta_do_escopo_decide_se_cabe() {
        let mut f = ate_local(10 * GB, false);
        assert!(f.requisitos()[2].atende);
        // A ponte mede a pasta do escopo novo e chama `definir_espaco_livre`.
        f.acionar(Gesto::EscolherEscopo(Escopo::SoParaMim));
        f.definir_espaco_livre(10 * MB);
        let espaco = &f.requisitos()[2];
        assert!(!espaco.atende);
        assert!(espaco.critico);
        assert_eq!(espaco.valor, "10 MB de 164 MB");
        let instalar = f.botoes().into_iter().find(|b| b.gesto == Gesto::Instalar);
        assert_eq!(instalar.map(|b| b.habilitado), Some(false));
        f.definir_espaco_livre(10 * GB);
        assert!(f.requisitos()[2].atende);
    }

    #[test]
    fn cycles_mostra_a_ajuda_so_quando_o_componente_existe() {
        let com = ate_local(10 * GB, true);
        assert_eq!(opcao(&com, Opcao::Cycles).ajuda, AJUDA_CYCLES);
        let sem = ate_local(10 * GB, false);
        assert!(opcao(&sem, Opcao::Cycles).ajuda.is_empty());
    }

    #[test]
    fn cycles_sem_componente_fica_desabilitado() {
        let mut f = ate_local(10 * GB, false);
        let cycles = opcao(&f, Opcao::Cycles);
        assert!(!cycles.disponivel);
        assert!(!cycles.ligado);
        assert_eq!(cycles.nota, "não incluído nesta versão");
        f.acionar(Gesto::AlternarOpcao(Opcao::Cycles));
        assert!(!opcao(&f, Opcao::Cycles).ligado);
    }

    #[test]
    fn cycles_disponivel_liga_e_entra_no_espaco() {
        let mut f = ate_local(10 * GB, true);
        let antes = f.espaco_necessario();
        let cycles = opcao(&f, Opcao::Cycles);
        assert!(cycles.disponivel);
        assert_eq!(cycles.nota, "OPCIONAL · 400 MB");
        f.acionar(Gesto::AlternarOpcao(Opcao::Cycles));
        assert!(opcao(&f, Opcao::Cycles).ligado);
        assert_eq!(f.espaco_necessario(), antes + 400 * MB);
        assert_eq!(f.rodape(), "Espaço necessário: 564 MB · livre: 10,0 GB");
    }

    #[test]
    fn instalar_bloqueado_quando_o_cycles_nao_cabe() {
        let livre = 100 * MB + MARGEM_DE_ESPACO + 1;
        let mut f = ate_local(livre, true);
        assert!(f.instalar_habilitado());
        f.acionar(Gesto::AlternarOpcao(Opcao::Cycles));
        assert!(!f.instalar_habilitado());
        assert_eq!(f.acionar(Gesto::Instalar), None);
        assert_eq!(f.tela(), Tela::Local);
    }

    #[test]
    fn instalar_monta_o_pedido_com_as_opcoes() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::AlternarOpcao(Opcao::Cycles));
        f.acionar(Gesto::AlternarOpcao(Opcao::AbrirAxarq));
        let comando = f.acionar(Gesto::Instalar).expect("comando");
        match comando {
            Comando::Instalar(p) => {
                assert_eq!(p.pasta, PathBuf::from(TODOS));
                assert_eq!(p.escopo, Escopo::TodosUsuarios);
                assert!(p.todos_componentes);
                assert!(p.atalho_area);
                assert!(!p.associar);
            }
            outro => panic!("comando inesperado: {outro:?}"),
        }
        assert_eq!(f.tela(), Tela::Andamento);
        assert!(f.em_curso());
        assert_eq!(f.acionar(Gesto::Instalar), None);
    }

    #[test]
    fn etapas_da_instalacao_seguem_as_opcoes() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        let nomes: Vec<&str> = f
            .andamento()
            .expect("andamento")
            .etapas
            .iter()
            .map(|e| e.nome)
            .collect();
        assert_eq!(
            nomes,
            [
                "Conferindo o computador",
                "Copiando o programa",
                "Associando arquivos .axarq",
                "Criando atalhos",
            ]
        );
    }

    #[test]
    fn etapas_da_instalacao_com_tudo_ligado() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::AlternarOpcao(Opcao::Cycles));
        f.acionar(Gesto::Instalar);
        let n = f.andamento().expect("andamento").etapas.len();
        assert_eq!(n, 5);
        let mut g = ate_local(10 * GB, true);
        g.acionar(Gesto::AlternarOpcao(Opcao::AbrirAxarq));
        g.acionar(Gesto::Instalar);
        let nomes: Vec<&str> = g
            .andamento()
            .expect("andamento")
            .etapas
            .iter()
            .map(|e| e.nome)
            .collect();
        assert_eq!(
            nomes,
            [
                "Conferindo o computador",
                "Copiando o programa",
                "Criando atalhos"
            ]
        );
    }

    #[test]
    fn andamento_marca_feita_agora_e_depois_pela_fracao() {
        let mut f = manutencao_confirmando("1.1.0", Operacao::Atualizar);
        f.acionar(Gesto::Confirmar);
        f.evento(Evento::Andamento(Andamento {
            fracao: 0.3,
            etapa: "Copiando a versão nova",
        }));
        let etapas = f.andamento().expect("andamento").etapas;
        let situacoes: Vec<Situacao> = etapas.iter().map(|e| e.situacao).collect();
        assert_eq!(
            situacoes,
            [
                Situacao::Feita,
                Situacao::Agora,
                Situacao::Depois,
                Situacao::Depois
            ]
        );
    }

    #[test]
    fn andamento_percentual_e_etapa_atual() {
        let mut f = manutencao_confirmando("1.1.0", Operacao::Atualizar);
        f.acionar(Gesto::Confirmar);
        f.evento(Evento::Andamento(Andamento {
            fracao: 0.5,
            etapa: "motor",
        }));
        let a = f.andamento().expect("andamento");
        assert_eq!(a.percentual, 50);
        assert_eq!(a.etapa_atual, "Conferindo os arquivos…");
        assert_eq!(a.rotulo, "ATUALIZANDO");
        assert!(a.dica.is_some());
    }

    #[test]
    fn andamento_nao_volta_e_aceita_nan_como_zero() {
        let mut f = manutencao_confirmando("1.1.0", Operacao::Atualizar);
        f.acionar(Gesto::Confirmar);
        f.evento(Evento::Andamento(Andamento {
            fracao: 0.6,
            etapa: "x",
        }));
        f.evento(Evento::Andamento(Andamento {
            fracao: 0.2,
            etapa: "x",
        }));
        assert_eq!(f.andamento().expect("andamento").percentual, 60);
        let mut g = manutencao_confirmando("1.1.0", Operacao::Atualizar);
        g.acionar(Gesto::Confirmar);
        g.evento(Evento::Andamento(Andamento {
            fracao: f32::NAN,
            etapa: "x",
        }));
        assert_eq!(g.andamento().expect("andamento").percentual, 0);
    }

    #[test]
    fn andamento_em_cem_por_cento_mostra_finalizando_e_todas_feitas() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Andamento(Andamento {
            fracao: 1.0,
            etapa: "fim",
        }));
        let a = f.andamento().expect("andamento");
        assert_eq!(a.etapa_atual, "Finalizando…");
        assert!(a.etapas.iter().all(|e| e.situacao == Situacao::Feita));
    }

    #[test]
    fn dicas_giram_e_so_aparecem_na_instalacao_e_na_atualizacao() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        assert_eq!(f.andamento().expect("andamento").dica, Some(DICAS[0]));
        for _ in 0..4 {
            f.proxima_dica();
        }
        assert_eq!(f.andamento().expect("andamento").dica, Some(DICAS[0]));
        f.proxima_dica();
        assert_eq!(f.andamento().expect("andamento").dica, Some(DICAS[1]));

        let mut d = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        d.acionar(Gesto::Confirmar);
        assert_eq!(d.andamento().expect("andamento").dica, None);
    }

    #[test]
    fn concluido_leva_ao_fim_com_lembrete_e_abrir() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Concluido(relatorio()));
        assert_eq!(f.tela(), Tela::Fim);
        assert!(!f.em_curso());
        assert_eq!(f.titulo(), "Tudo pronto");
        let fim = f.fim();
        assert_eq!(fim.lembrete_mouse, Some(TEXTO_LEMBRETE_MOUSE));
        assert!(fim.pode_abrir);
        assert!(fim.abrir_marcado);
        assert!(f.relatorio().is_some());
    }

    #[test]
    fn concluir_fecha_abrindo_a_pasta_se_marcado() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Concluido(relatorio()));
        assert_eq!(
            f.acionar(Gesto::Concluir),
            Some(Comando::Fechar {
                abrir_programa: Some(PathBuf::from(TODOS))
            })
        );
        f.acionar(Gesto::AlternarAbrirPrograma);
        assert!(!f.abrir_programa());
        assert_eq!(
            f.acionar(Gesto::Concluir),
            Some(Comando::Fechar {
                abrir_programa: None
            })
        );
    }

    #[test]
    fn fim_da_desinstalacao_nao_oferece_abrir() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        f.acionar(Gesto::Confirmar);
        f.evento(Evento::Concluido(relatorio()));
        assert_eq!(f.tela(), Tela::Fim);
        assert_eq!(f.titulo(), "Desinstalado");
        let fim = f.fim();
        assert!(!fim.pode_abrir);
        assert_eq!(fim.lembrete_mouse, None);
        assert_eq!(
            f.acionar(Gesto::Concluir),
            Some(Comando::Fechar {
                abrir_programa: None
            })
        );
    }

    #[test]
    fn cancelar_no_andamento_volta_para_local_e_trava_nova_instalacao() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        assert_eq!(f.acionar(Gesto::Cancelar), Some(Comando::CancelarOperacao));
        assert_eq!(f.tela(), Tela::Local);
        assert!(f.cancelando());
        assert!(f.em_curso());
        assert!(!f.instalar_habilitado());
        assert_eq!(f.acionar(Gesto::Instalar), None);
        f.evento(Evento::Falhou(Erro::new(Codigo::Cancelado, "cancelado")));
        assert_eq!(f.tela(), Tela::Local);
        assert!(!f.em_curso());
        assert!(f.instalar_habilitado());
        assert!(f.erro().is_none());
    }

    #[test]
    fn cancelar_na_manutencao_volta_para_escolher() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Reparar);
        f.acionar(Gesto::Confirmar);
        assert_eq!(f.tela(), Tela::Andamento);
        assert_eq!(f.acionar(Gesto::Cancelar), Some(Comando::CancelarOperacao));
        assert_eq!(f.tela(), Tela::Manutencao);
        f.evento(Evento::Falhou(Erro::new(Codigo::Cancelado, "cancelado")));
        assert_eq!(f.tela(), Tela::Manutencao);
        assert!(!f.em_curso());
    }

    #[test]
    fn concluido_depois_do_cancelamento_vai_ao_fim() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.acionar(Gesto::Cancelar);
        f.evento(Evento::Concluido(relatorio()));
        assert_eq!(f.tela(), Tela::Fim);
    }

    #[test]
    fn cancelado_com_a_tela_ja_saida_nao_muda_nada() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.acionar(Gesto::Cancelar);
        f.acionar(Gesto::Comecar);
        f.evento(Evento::Falhou(Erro::new(Codigo::Cancelado, "cancelado")));
        assert_eq!(f.tela(), Tela::Local);
    }

    #[test]
    fn erro_mostra_a_tela_de_erro_e_outra_pasta_volta_para_local() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Falhou(
            Erro::new(Codigo::SemEspaco, "Sem espaço no disco.").em(r"D:\Arq"),
        ));
        assert_eq!(f.tela(), Tela::Erro);
        assert_eq!(f.titulo(), TITULO_ERRO);
        let erro = f.erro().expect("erro");
        assert_eq!(erro.codigo, Codigo::SemEspaco);
        assert_eq!(erro.mensagem, "Sem espaço no disco.");
        assert_eq!(f.acionar(Gesto::OutraPasta), Some(Comando::EscolherPasta));
        assert_eq!(f.tela(), Tela::Local);
        f.definir_pasta(PathBuf::from(r"E:\Arq"));
        assert_eq!(f.pasta(), PathBuf::from(r"E:\Arq"));
    }

    #[test]
    fn erro_tentar_de_novo_repete_o_mesmo_pedido() {
        let mut f = ate_local(10 * GB, true);
        let primeiro = f.acionar(Gesto::Instalar).expect("comando");
        f.evento(Evento::Falhou(Erro::new(Codigo::Arquivo, "falha")));
        assert!(
            f.botoes()
                .iter()
                .any(|b| b.gesto == Gesto::TentarDeNovo && b.habilitado)
        );
        assert_eq!(f.acionar(Gesto::TentarDeNovo), Some(primeiro));
        assert_eq!(f.tela(), Tela::Andamento);
        assert!(f.em_curso());
        assert!(f.erro().is_none());
    }

    #[test]
    fn erro_ao_abrir_tem_tentar_de_novo_e_fechar() {
        let mut f = Fluxo::novo(entrada(10 * GB, None, true));
        f.falha_ao_abrir(Erro::new(Codigo::Registro, "registro"));
        assert_eq!(f.tela(), Tela::Erro);
        assert!(f.falha_na_abertura());
        // Não há pedido para repetir: a janela refaz a abertura (`telas::recomecar`).
        assert_eq!(f.acionar(Gesto::TentarDeNovo), None);
        assert_eq!(f.tela(), Tela::Erro);
        let botoes = f.botoes();
        let tentar = botoes.iter().find(|b| b.gesto == Gesto::TentarDeNovo);
        assert_eq!(tentar.map(|b| b.habilitado), Some(true));
        assert!(
            botoes
                .iter()
                .any(|b| b.gesto == Gesto::Fechar && b.habilitado)
        );
        assert!(matches!(
            f.acionar(Gesto::Fechar),
            Some(Comando::Fechar {
                abrir_programa: None
            })
        ));
    }

    /// B1: a tela de erro da abertura tem saída (Fechar) e tentativa (Tentar de novo).
    #[test]
    fn erro_da_recuperacao_na_abertura_tem_saida() {
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), true));
        f.falha_ao_abrir(Erro::new(Codigo::Recuperacao, "diário pela metade"));
        assert_eq!(f.tela(), Tela::Erro);
        let rotulos: Vec<&str> = f.botoes().iter().map(|b| b.rotulo).collect();
        assert_eq!(rotulos, ["Copiar detalhes", "Fechar", "Tentar de novo"]);
        assert_eq!(
            f.texto_do_erro().0,
            "Não foi possível terminar a operação anterior"
        );
    }

    /// I9: título e texto conforme a falha e a operação.
    #[test]
    fn texto_do_erro_muda_conforme_a_falha_e_a_operacao() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Falhou(Erro::new(Codigo::Windows, "UAC recusado")));
        assert_ne!(
            f.texto_do_erro().1,
            "Não foi possível gravar na pasta escolhida. Nada ficou pela metade: o instalador desfez o que tinha copiado."
        );
        assert_eq!(f.texto_do_erro().0, "O Windows não concluiu o pedido");

        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Falhou(Erro::new(Codigo::Arquivo, "falha")));
        assert_eq!(f.texto_do_erro().0, "A instalação não terminou");

        let mut f = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        f.acionar(Gesto::Confirmar);
        f.evento(Evento::Falhou(Erro::new(Codigo::Arquivo, "falha")));
        assert_eq!(f.texto_do_erro().0, "A desinstalação não terminou");

        let mut f = Fluxo::novo(entrada(10 * GB, None, true));
        f.falha_ao_abrir(Erro::new(Codigo::PacoteAusente, "sem pacote"));
        assert_eq!(f.texto_do_erro().0, "O programa não está neste instalador");
    }

    /// I3: com operação em curso, Fechar e Cancelar das boas-vindas e da manutenção não valem.
    #[test]
    fn fechar_durante_o_desfazer_nao_e_aceito() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Reparar);
        assert!(f.acionar(Gesto::Confirmar).is_some());
        assert_eq!(f.acionar(Gesto::Cancelar), Some(Comando::CancelarOperacao));
        assert!(f.em_curso(), "a operação ainda está desfazendo");
        assert_eq!(f.tela(), Tela::Manutencao);
        let fechar = f
            .botoes()
            .into_iter()
            .find(|b| b.gesto == Gesto::Fechar)
            .unwrap();
        assert!(!fechar.habilitado);
        assert_eq!(f.acionar(Gesto::Fechar), None);
        assert_eq!(f.acionar(Gesto::Cancelar), None);
        assert!(f.em_curso());

        // Mesmo caminho pela instalação: Cancelar nas boas-vindas não vale.
        let mut f = ate_local(10 * GB, false);
        assert!(f.acionar(Gesto::Instalar).is_some());
        f.acionar(Gesto::Cancelar);
        f.acionar(Gesto::Voltar);
        f.acionar(Gesto::Voltar);
        assert_eq!(f.tela(), Tela::Boasvindas);
        assert!(f.em_curso());
        assert_eq!(f.acionar(Gesto::Cancelar), None);
        let cancelar = f
            .botoes()
            .into_iter()
            .find(|b| b.gesto == Gesto::Cancelar)
            .unwrap();
        assert!(!cancelar.habilitado);
    }

    /// Sem operação, Fechar da manutenção continua valendo (o laço termina).
    #[test]
    fn fechar_sem_operacao_fecha() {
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), false));
        assert!(matches!(
            f.acionar(Gesto::Fechar),
            Some(Comando::Fechar { .. })
        ));
    }

    #[test]
    fn copiar_detalhes_devolve_o_texto_do_erro() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        f.evento(Evento::Falhou(Erro::new(Codigo::Arquivo, "falha")));
        match f.acionar(Gesto::CopiarDetalhes) {
            Some(Comando::CopiarDetalhes(texto)) => assert!(texto.contains("INST-")),
            outro => panic!("comando inesperado: {outro:?}"),
        }
    }

    #[test]
    fn evento_sem_operacao_nao_muda_a_tela() {
        let mut f = Fluxo::novo(entrada(10 * GB, None, true));
        f.evento(Evento::Concluido(relatorio()));
        f.evento(Evento::Falhou(Erro::new(Codigo::Arquivo, "falha")));
        assert_eq!(f.tela(), Tela::Boasvindas);
    }

    #[test]
    fn gesto_fora_da_tela_nao_faz_nada() {
        let mut f = Fluxo::novo(entrada(10 * GB, None, true));
        assert_eq!(f.acionar(Gesto::Concluir), None);
        assert_eq!(f.acionar(Gesto::Instalar), None);
        assert_eq!(f.acionar(Gesto::Confirmar), None);
        assert_eq!(f.tela(), Tela::Boasvindas);
    }

    #[test]
    fn acao_da_linha_de_comando_reparar_fica_marcada_na_manutencao() {
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), false));
        assert!(f.abrir_na_acao(Operacao::Reparar));
        assert_eq!(f.tela(), Tela::Manutencao);
        assert_eq!(f.acao(), Operacao::Reparar);
    }

    #[test]
    fn acao_da_linha_de_comando_desinstalar_vai_direto_a_confirmacao() {
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), false));
        assert!(f.abrir_na_acao(Operacao::Desinstalar));
        assert_eq!(f.tela(), Tela::Confirmar);
        assert_eq!(f.confirmacao().rotulo_botao, "Desinstalar");
        assert!(matches!(
            f.acionar(Gesto::Confirmar),
            Some(Comando::Desinstalar(_))
        ));
    }

    #[test]
    fn acao_inicial_sem_instalacao_ou_indisponivel_nao_muda_nada() {
        let mut sem = Fluxo::novo(entrada(10 * GB, None, false));
        assert!(!sem.abrir_na_acao(Operacao::Desinstalar));
        assert_eq!(sem.tela(), Tela::Boasvindas);

        // Versão igual: Atualizar não existe, então a ação é recusada.
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), false));
        assert!(!f.abrir_na_acao(Operacao::Atualizar));
        assert_eq!(f.tela(), Tela::Manutencao);
        assert_eq!(f.acao(), Operacao::Reparar);
    }

    #[test]
    fn manutencao_abre_direto_com_a_instalacao_achada() {
        let f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), true));
        assert_eq!(f.modo(), Modo::Manutencao);
        assert_eq!(f.tela(), Tela::Manutencao);
        assert_eq!(f.titulo(), TITULO_MANUTENCAO);
        assert_eq!(f.pasta(), PathBuf::from(INSTALADA));
        assert_eq!(f.rodape(), format!("Instalado em {INSTALADA}"));
        let nomes: Vec<&str> = f.passos().iter().map(|p| p.nome).collect();
        assert_eq!(nomes, ["Escolher", "Confirmar", "Andamento", "Pronto"]);
        assert_eq!(f.passos()[0].situacao, Situacao::Agora);
    }

    #[test]
    fn atualizar_so_aparece_com_versao_maior() {
        let igual = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), false));
        let nomes: Vec<&str> = igual.acoes().iter().map(|a| a.nome).collect();
        assert_eq!(nomes, ["Reparar", "Desinstalar"]);
        assert_eq!(igual.acao(), Operacao::Reparar);

        let antiga = Fluxo::novo(entrada(10 * GB, Some("1.1.9"), false));
        let acoes = antiga.acoes();
        assert_eq!(acoes.len(), 3);
        assert_eq!(acoes[0].selo.as_deref(), Some("NOVA 1.2.0"));
        assert!(acoes[0].escolhida);
        assert_eq!(antiga.acao(), Operacao::Atualizar);
    }

    #[test]
    fn escolher_atualizar_indisponivel_e_ignorado() {
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), false));
        f.acionar(Gesto::EscolherAcao(Operacao::Atualizar));
        assert_eq!(f.acao(), Operacao::Reparar);
    }

    #[test]
    fn manutencao_confirmar_atualizar_leva_ao_andamento() {
        let mut f = manutencao_confirmando("1.1.0", Operacao::Atualizar);
        let c = f.acionar(Gesto::Confirmar).expect("comando");
        assert_eq!(
            c,
            Comando::Atualizar(PedidoAtualizar {
                pasta: PathBuf::from(INSTALADA),
                todos_componentes: false,
                adicionar_componentes: Vec::new(),
                remover_componentes: Vec::new(),
            })
        );
        assert_eq!(f.tela(), Tela::Andamento);
        assert_eq!(f.titulo(), "ATUALIZANDO");
    }

    #[test]
    fn manutencao_reparar_gera_pedido_de_reparo() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Reparar);
        assert_eq!(
            f.acionar(Gesto::Confirmar),
            Some(Comando::Reparar(PedidoReparar {
                pasta: PathBuf::from(INSTALADA),
            }))
        );
    }

    #[test]
    fn desinstalar_respeita_apagar_configuracoes() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        let confirmacao = f.confirmacao();
        assert!(confirmacao.aviso_verde);
        assert_eq!(confirmacao.estilo, Estilo::Perigo);
        assert_eq!(confirmacao.rotulo_botao, "Desinstalar");
        let apagar = confirmacao.apagar.expect("opção");
        assert!(!apagar.marcado);
        assert_eq!(apagar.texto, TEXTO_APAGAR_CONFIG);

        f.acionar(Gesto::AlternarApagarConfig);
        assert!(f.apagar_config());
        let c = f.acionar(Gesto::Confirmar).expect("comando");
        assert_eq!(
            c,
            Comando::Desinstalar(PedidoDesinstalar {
                pasta: PathBuf::from(INSTALADA),
                apagar_config: true,
            })
        );
        let nomes: Vec<&str> = f
            .andamento()
            .expect("andamento")
            .etapas
            .iter()
            .map(|e| e.nome)
            .collect();
        assert_eq!(nomes.last(), Some(&"Apagando suas configurações"));
        assert_eq!(nomes.len(), 4);
    }

    #[test]
    fn confirmacao_de_reparar_nao_tem_aviso_verde_nem_opcao() {
        let f = manutencao_confirmando("1.2.0", Operacao::Reparar);
        let c = f.confirmacao();
        assert!(!c.aviso_verde);
        assert!(c.apagar.is_none());
        assert_eq!(c.titulo, "Reparar a instalação");
        assert_eq!(c.rotulo_botao, "Reparar agora");
        assert_eq!(c.estilo, Estilo::Primario);
    }

    #[test]
    fn apagar_configuracoes_so_vale_na_desinstalacao() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Reparar);
        f.acionar(Gesto::AlternarApagarConfig);
        assert!(!f.apagar_config());
    }

    #[test]
    fn confirmar_voltar_leva_a_escolher() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Reparar);
        assert_eq!(f.acionar(Gesto::Voltar), None);
        assert_eq!(f.tela(), Tela::Manutencao);
    }

    #[test]
    fn manutencao_fechar_fecha_sem_abrir() {
        let mut f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), true));
        assert_eq!(
            f.acionar(Gesto::Fechar),
            Some(Comando::Fechar {
                abrir_programa: None
            })
        );
    }

    /// N2 (antes, sonda n1): Fechar na tela de Erro da desinstalação não pode sair com sucesso.
    #[test]
    fn fechar_no_erro_da_desinstalacao_sai_com_codigo_de_erro() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        assert!(matches!(
            f.acionar(Gesto::Confirmar),
            Some(Comando::Desinstalar(_))
        ));
        f.evento(Evento::Falhou(Erro::new(Codigo::Arquivo, "falha")));
        assert_eq!(f.tela(), Tela::Erro);
        assert_eq!(
            f.acionar(Gesto::Fechar),
            Some(Comando::Fechar {
                abrir_programa: None
            })
        );
        assert_eq!(f.codigo_de_saida(), CODIGO_ERRO);
    }

    /// N2 (antes, sonda n1b): Cancelar, esperar o desfazer e Fechar não contam como sucesso.
    #[test]
    fn cancelar_e_fechar_depois_saem_com_codigo_de_fechado() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        assert!(matches!(
            f.acionar(Gesto::Confirmar),
            Some(Comando::Desinstalar(_))
        ));
        assert_eq!(f.acionar(Gesto::Cancelar), Some(Comando::CancelarOperacao));
        f.evento(Evento::Falhou(Erro::new(Codigo::Cancelado, "cancelado")));
        assert!(!f.em_curso());
        assert_eq!(f.tela(), Tela::Manutencao);
        assert!(matches!(
            f.acionar(Gesto::Fechar),
            Some(Comando::Fechar { .. })
        ));
        assert_eq!(f.codigo_de_saida(), CODIGO_FECHADO_SEM_CONCLUIR);
    }

    /// N2: só a operação concluída sai com 0 (e então o pai pode apagar a configuração).
    #[test]
    fn so_desinstalacao_concluida_sai_com_codigo_de_sucesso() {
        let mut f = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        assert_eq!(f.codigo_de_saida(), CODIGO_FECHADO_SEM_CONCLUIR);
        assert!(f.acionar(Gesto::Confirmar).is_some());
        assert_eq!(f.codigo_de_saida(), CODIGO_FECHADO_SEM_CONCLUIR);
        f.evento(Evento::Concluido(relatorio()));
        assert_eq!(f.tela(), Tela::Fim);
        assert_eq!(f.codigo_de_saida(), CODIGO_CONCLUIDO);
    }

    /// N2: Fechar sem operação (Manutenção ou boas-vindas) não é sucesso.
    #[test]
    fn fechar_sem_operacao_sai_com_codigo_de_fechado() {
        let f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), true));
        assert_eq!(f.codigo_de_saida(), CODIGO_FECHADO_SEM_CONCLUIR);
        let f = Fluxo::novo(entrada(10 * GB, None, true));
        assert_eq!(f.codigo_de_saida(), CODIGO_FECHADO_SEM_CONCLUIR);
    }

    #[test]
    fn botoes_da_manutencao_e_da_confirmacao() {
        let f = Fluxo::novo(entrada(10 * GB, Some("1.2.0"), true));
        let rotulos: Vec<&str> = f.botoes().iter().map(|b| b.rotulo).collect();
        assert_eq!(rotulos, ["Fechar", "Continuar"]);
        let confirmar = manutencao_confirmando("1.2.0", Operacao::Desinstalar);
        let rotulos: Vec<&str> = confirmar.botoes().iter().map(|b| b.rotulo).collect();
        assert_eq!(rotulos, ["Voltar", "Desinstalar"]);
    }

    #[test]
    fn botao_cancelar_do_andamento_some_habilitado_so_antes_de_cancelar() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        let antes = f.botoes().into_iter().find(|b| b.gesto == Gesto::Cancelar);
        assert_eq!(antes.map(|b| b.habilitado), Some(true));
        f.acionar(Gesto::Cancelar);
        assert!(f.cancelando());
        assert_eq!(f.tela(), Tela::Local);
    }

    #[test]
    fn versao_mais_nova_compara_partes_numericas() {
        assert!(versao_mais_nova("1.10.0", "1.9.9"));
        assert!(versao_mais_nova("1.2.1", "1.2"));
        assert!(!versao_mais_nova("1.2", "1.2.0"));
        assert!(!versao_mais_nova("1.2.0", "1.2.1"));
        assert!(!versao_mais_nova("x.y", "1.0"));
        assert!(!versao_mais_nova("1.2.0", ""));
    }

    #[test]
    fn formatar_tamanho_em_mb_e_gb() {
        assert_eq!(formatar_tamanho(0), "0 MB");
        assert_eq!(formatar_tamanho(1), "1 MB");
        assert_eq!(formatar_tamanho(MB + 1), "2 MB");
        assert_eq!(formatar_tamanho(GB / 2 * 3), "1,5 GB");
        assert_eq!(formatar_tamanho(2 * GB), "2,0 GB");
    }

    #[test]
    fn comando_informa_operacao_e_pasta() {
        let c = Comando::Reparar(PedidoReparar {
            pasta: PathBuf::from(INSTALADA),
        });
        assert_eq!(c.operacao(), Some(Operacao::Reparar));
        assert_eq!(c.pasta(), Some(Path::new(INSTALADA)));
        assert_eq!(Comando::EscolherPasta.operacao(), None);
        assert_eq!(Comando::EscolherPasta.pasta(), None);
    }

    #[test]
    fn passos_da_instalacao_no_andamento_e_no_fim() {
        let mut f = ate_local(10 * GB, true);
        f.acionar(Gesto::Instalar);
        let situacoes: Vec<Situacao> = f.passos().iter().map(|p| p.situacao).collect();
        assert_eq!(
            situacoes,
            [
                Situacao::Feita,
                Situacao::Feita,
                Situacao::Feita,
                Situacao::Agora,
                Situacao::Depois
            ]
        );
        f.evento(Evento::Concluido(relatorio()));
        assert_eq!(f.passo_atual(), 4);
    }

    #[test]
    fn requisitos_mostram_o_espaco_da_instalacao_padrao() {
        let f = Fluxo::novo(entrada(10 * GB, None, true));
        let espaco = &f.requisitos()[2];
        assert_eq!(espaco.valor, "10,0 GB de 164 MB");
        assert!(espaco.atende);
        assert_eq!(f.requisitos()[0].valor, "Windows 11 (25H2)");
    }

    #[test]
    fn requisitos_com_o_mesmo_texto_do_desenho() {
        let f = Fluxo::novo(entrada(10 * GB, None, true));
        let nomes: Vec<&str> = f.requisitos().iter().map(|r| r.nome).collect();
        assert_eq!(
            nomes,
            [
                "Windows 64 bits",
                "Placa de vídeo com DirectX 12 ou Vulkan",
                "Espaço livre no disco",
            ]
        );
    }

    #[test]
    fn local_mostra_o_botao_instalar_e_voltar() {
        let f = ate_local(10 * GB, true);
        let rotulos: Vec<&str> = f.botoes().iter().map(|b| b.rotulo).collect();
        assert_eq!(rotulos, ["Voltar", "Instalar"]);
        assert_eq!(f.titulo(), "Local da instalação");
    }

    #[test]
    fn espaco_necessario_conta_o_tamanho_do_instalador_com_overlay() {
        let mut e = entrada(900 * MB, None, false);
        e.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_ACERVO.into(),
            tamanho: 540 * MB,
            modelos: 0,
        });
        e.pacote.tamanho_instalador = 600 * MB;

        // Mínimo obrigatório: 100 MB (programa) + 600 MB (manutencao.exe) + 64 MB (margem) = 764 MB.
        // Com acervo: +540 MB = 1304 MB.
        // Com 900 MB livres, o usuário consegue avançar da tela Boas-vindas (cabe_minimo = true),
        // mas na tela Local "Instalar" só habilita após desmarcar o acervo opcional.
        let mut f = Fluxo::novo(e);
        assert!(f.comecar_habilitado());
        assert_eq!(f.espaco_minimo_obrigatorio(), 764 * MB);
        assert_eq!(f.espaco_necessario(), 1304 * MB);
        assert!(!f.instalar_habilitado());

        f.acionar(Gesto::Comecar);
        assert_eq!(f.tela(), Tela::Licenca);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);
        assert_eq!(f.tela(), Tela::Local);
        assert!(!f.instalar_habilitado());

        f.acionar(Gesto::AlternarOpcao(Opcao::Acervo));
        assert_eq!(f.espaco_necessario(), 764 * MB);
        assert!(f.instalar_habilitado());
    }

    /// Entrada com o programa e os pacotes de biblioteca: objetos (com `modelos` GLB) e o extra.
    fn com_biblioteca(modelos_objetos: u32) -> Entrada {
        let mut dados = entrada(10 * GB, None, false);
        dados.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_OBJETOS.into(),
            tamanho: 40 * MB,
            modelos: modelos_objetos,
        });
        dados.pacote.componentes.push(ComponentePacote {
            id: COMPONENTE_EXTRA.into(),
            tamanho: 35 * MB,
            modelos: 75,
        });
        dados
    }

    #[test]
    fn objetos_vem_marcados_e_o_extra_desmarcado_com_o_rotulo_do_pacote() {
        let mut f = Fluxo::novo(com_biblioteca(150));
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);

        let objetos = opcao(&f, Opcao::Objetos);
        assert!(objetos.disponivel && objetos.ligado);
        // O número de modelos vem do pacote (150 GLB), não de um texto fixo.
        assert_eq!(objetos.nome, "Objetos 3D (150 modelos)");

        let extra = opcao(&f, Opcao::Extra);
        assert!(extra.disponivel && !extra.ligado);
        assert_eq!(extra.ajuda, AJUDA_EXTRA);

        let Some(Comando::Instalar(pedido)) = f.acionar(Gesto::Instalar) else {
            panic!("a instalação devia sair");
        };
        assert_eq!(
            pedido.componentes_opcionais,
            vec![COMPONENTE_OBJETOS.to_string()]
        );
        assert!(!pedido.todos_componentes);
    }

    #[test]
    fn sem_extra_no_pacote_o_nome_e_curto_e_a_ajuda_some() {
        let mut dados = com_biblioteca(150);
        dados
            .pacote
            .componentes
            .retain(|c| c.id != COMPONENTE_EXTRA);
        let mut f = Fluxo::novo(dados);
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);

        let extra = opcao(&f, Opcao::Extra);
        assert!(!extra.disponivel && !extra.ligado);
        assert_eq!(extra.nome, NOME_EXTRA_AUSENTE);
        assert_eq!(extra.nota, NOTA_ACERVO_INDISPONIVEL);
        assert!(extra.ajuda.is_empty(), "sem o extra, a explicação some");
    }

    #[test]
    fn extra_ligado_entra_no_pedido_e_nas_etapas() {
        let mut f = Fluxo::novo(com_biblioteca(150));
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);
        f.acionar(Gesto::AlternarOpcao(Opcao::Extra));
        assert!(opcao(&f, Opcao::Extra).ligado);

        let Some(Comando::Instalar(pedido)) = f.acionar(Gesto::Instalar) else {
            panic!("a instalação devia sair");
        };
        assert!(
            pedido
                .componentes_opcionais
                .contains(&COMPONENTE_EXTRA.to_string())
        );
        // Com os dois opcionais disponíveis marcados, o pedido sai como "todos".
        assert!(pedido.todos_componentes);
        assert!(pedido.componentes_opcionais.len() >= 2);
    }

    #[test]
    fn pacote_antigo_sem_biblioteca_deixa_as_opcoes_desabilitadas() {
        // Pacote sem objetos nem extra (pacote antigo): a tela mostra as duas desabilitadas e instala.
        let mut f = Fluxo::novo(entrada(10 * GB, None, false));
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);
        for opcao_biblioteca in [Opcao::Objetos, Opcao::Extra] {
            let vista = opcao(&f, opcao_biblioteca);
            assert!(!vista.disponivel && !vista.ligado);
            assert_eq!(vista.nota, NOTA_ACERVO_INDISPONIVEL);
            f.acionar(Gesto::AlternarOpcao(opcao_biblioteca));
            assert!(!opcao(&f, opcao_biblioteca).ligado);
        }
        let Some(Comando::Instalar(pedido)) = f.acionar(Gesto::Instalar) else {
            panic!("a instalação devia sair");
        };
        assert!(pedido.componentes_opcionais.is_empty());
    }

    #[test]
    fn etapas_da_instalacao_com_objetos_e_extra() {
        let mut f = Fluxo::novo(com_biblioteca(150));
        f.acionar(Gesto::Comecar);
        f.acionar(Gesto::AlternarAceite);
        f.acionar(Gesto::Avancar);
        f.acionar(Gesto::AlternarOpcao(Opcao::Extra));
        f.acionar(Gesto::Instalar);
        let nomes: Vec<&str> = f
            .andamento()
            .expect("andamento")
            .etapas
            .iter()
            .map(|e| e.nome)
            .collect();
        assert!(nomes.contains(&"Instalando os objetos 3D"), "{nomes:?}");
        assert!(nomes.contains(&"Instalando os modelos extras"), "{nomes:?}");
    }
}
