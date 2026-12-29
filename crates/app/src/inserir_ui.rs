//! O diálogo "Inserir móvel": o ponto de partida (os da biblioteca, de balcão a nicho), o nome, as
//! medidas opcionais e os materiais e ferragens do **catálogo da empresa** que o móvel vai usar.
//!
//! Aqui se guarda só a **escolha** da pessoa e se monta o [`PedidoDeInsercao`]; quem confere o
//! pedido contra o catálogo, copia o que falta para o projeto e gera as chapas é
//! `Sessao::inserir_movel_de_partida`, num passo só de desfazer. Quando o pedido é mais largo que a
//! chapa, a pergunta "Dividir em módulos?" guarda o pedido e as medidas, e a inserção em módulos é
//! `Sessao::inserir_em_modulos`. Nada aqui toca no Slint.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use catalogo::CatalogoDaEmpresa;
use editor::modulos_em_texto;
use editor::{FamiliaDePartida, OfertaDeInsercao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{Ambiente, Id, Medida, Movel, Projeto, RegraFuracao, TipoFerragemDeCanto};

use crate::movel_ui::medida_positiva;

/// A ordem dos campos do diálogo.
const CAIXA: usize = 0;
const FUNDO: usize = 1;
const FRENTE: usize = 2;
const FITA_CAIXA: usize = 3;
const FITA_FRENTE: usize = 4;
const MINIFIX: usize = 5;
const CAVILHA: usize = 6;
const PARAFUSO: usize = 7;
const SUPORTE: usize = 8;
const DOBRADICA: usize = 9;
const PUXADOR: usize = 10;
const CORREDICA: usize = 11;
const PISTAO: usize = 12;
const TRILHO: usize = 13;
const ROLDANAS: usize = 14;
const LIGACAO: usize = 15;
const FERRAGEM_DE_CANTO: usize = 16;

/// Um campo do catálogo na janela: as opções (código e texto) e a escolha atual. Os dois diálogos
/// (Inserir móvel e Completar com o catálogo) usam o mesmo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Campo {
    pub(crate) rotulo: &'static str,
    /// (código, texto mostrado).
    pub(crate) opcoes: Vec<(String, String)>,
    pub(crate) obrigatorio: bool,
    pub(crate) atual: Option<usize>,
}

impl Campo {
    /// Passa para a opção seguinte (`+1`) ou anterior (`-1`). Os campos opcionais têm
    /// "(nenhum)" entre a última e a primeira opção.
    pub(crate) fn ciclar(&mut self, passo: i32) {
        let n = self.opcoes.len();
        if n == 0 {
            return;
        }
        // Posições 0..n são as opções; o opcional ganha a posição n para "(nenhum)".
        let total = if self.obrigatorio { n } else { n + 1 };
        let hoje = self.atual.unwrap_or(n);
        let nova = (hoje as i64 + i64::from(passo)).rem_euclid(total as i64) as usize;
        self.atual = if nova < n { Some(nova) } else { None };
    }

    /// O texto do valor que a janela mostra.
    pub(crate) fn texto(&self) -> String {
        match (self.atual, self.opcoes.is_empty()) {
            (Some(i), _) => self.opcoes[i].1.clone(),
            (None, true) => "(o catálogo não tem opções)".to_owned(),
            (None, false) => "(nenhum)".to_owned(),
        }
    }

    /// Tem mais de uma opção para escolher (ou é opcional e tem alguma, para o "(nenhum)").
    pub(crate) fn pode_trocar(&self) -> bool {
        self.opcoes.len() > 1 || (!self.obrigatorio && !self.opcoes.is_empty())
    }
}

/// Os campos do catálogo, na ordem da janela "Inserir móvel" (o índice é o da constante do campo).
/// Os nove primeiros são os do "Completar com o catálogo", na ordem de `CampoDeCompletar::TODOS`.
pub(crate) fn campos_do_catalogo(catalogo: &CatalogoDaEmpresa) -> Vec<Campo> {
    let chapas: Vec<_> = catalogo.chapas().collect();
    let opcoes_de_chapa: Vec<(String, String)> = chapas
        .iter()
        .map(|m| (m.codigo.clone(), texto_do(&m.codigo, &m.nome)))
        .collect();
    let opcoes_de_fita: Vec<(String, String)> = catalogo
        .fitas()
        .map(|m| (m.codigo.clone(), texto_do(&m.codigo, &m.nome)))
        .collect();
    let mais_fina = chapas
        .iter()
        .enumerate()
        .min_by_key(|(_, m)| m.espessura().map(|e| e.um()))
        .map(|(i, _)| i);
    let ferragens = |serve: fn(&RegraFuracao) -> bool| -> Vec<(String, String)> {
        catalogo
            .itens
            .iter()
            .filter(|i| serve(&i.regra))
            .map(|i| (i.codigo.clone(), texto_do(&i.codigo, &i.nome)))
            .collect()
    };
    let primeira = |o: &Vec<(String, String)>| if o.is_empty() { None } else { Some(0) };
    let mut campos = Vec::new();
    let mut campo = |rotulo, opcoes: Vec<(String, String)>, obrigatorio, atual: Option<usize>| {
        campos.push(Campo {
            rotulo,
            opcoes,
            obrigatorio,
            atual,
        });
    };
    let c0 = primeira(&opcoes_de_chapa);
    campo("Chapa da caixa", opcoes_de_chapa.clone(), true, c0);
    campo("Chapa do fundo", opcoes_de_chapa.clone(), true, mais_fina);
    campo("Chapa da frente", opcoes_de_chapa, true, c0);
    let f0 = primeira(&opcoes_de_fita);
    campo("Fita da caixa", opcoes_de_fita.clone(), false, f0);
    campo("Fita da frente", opcoes_de_fita, false, f0);
    for (rotulo, serve, padrao) in [
        ("Minifix", e_minifix as fn(&RegraFuracao) -> bool, true),
        ("Cavilha", e_cavilha, true),
        ("Parafuso de montagem", e_parafuso, false),
        ("Suporte de prateleira", e_suporte, true),
        ("Dobradiça", e_dobradica, true),
        ("Puxador", e_puxador, true),
        ("Corrediça (gavetas)", e_corredica, true),
        ("Pistão (basculante)", e_pistao, true),
        ("Trilho (portas de correr)", e_trilho, true),
        ("Roldanas (portas de correr)", e_roldanas, true),
        ("Dobradiça de ligação (porta em L)", e_ligacao, true),
        ("Ferragem de canto", e_ferragem_de_canto, false),
    ] {
        let o = ferragens(serve);
        let atual = if padrao { primeira(&o) } else { None };
        campo(rotulo, o, false, atual);
    }
    campos
}

/// O que a janela mostra de um campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampoTela {
    pub rotulo: String,
    pub valor: String,
    /// Tem mais de uma opção para escolher.
    pub pode_trocar: bool,
}

/// Quanto tempo a pergunta espera antes de aceitar o "Inserir N módulos" (contra o clique duplo do
/// "Inserir móvel", que cai no mesmo lugar do botão novo).
const ESPERA_DA_PERGUNTA: Duration = Duration::from_millis(500);

/// A pergunta "Dividir em módulos?" na janela. Guarda o pedido já conferido: o que se insere é o que
/// foi perguntado, e os campos da janela (cobertos) não mudam nada.
#[derive(Clone, Debug)]
pub struct PerguntaDeInsercao {
    oferta: OfertaDeInsercao,
    pedido: PedidoDeInsercao,
    medidas: [Option<Medida>; 2],
    modulos: u32,
    aberta_em: Instant,
}

impl PerguntaDeInsercao {
    /// A pergunta com a oferta, com o número de módulos no mínimo.
    fn nova(
        oferta: OfertaDeInsercao,
        pedido: PedidoDeInsercao,
        medidas: [Option<Medida>; 2],
        agora: Instant,
    ) -> Self {
        let modulos = oferta.minimo;
        Self {
            oferta,
            pedido,
            medidas,
            modulos,
            aberta_em: agora,
        }
    }

    /// Se "−" ainda tira um módulo (não está no mínimo).
    pub fn pode_menos(&self) -> bool {
        self.modulos > self.oferta.minimo
    }

    /// Se "+" ainda põe um módulo (não está no máximo).
    pub fn pode_mais(&self) -> bool {
        self.modulos < self.oferta.maximo
    }

    /// Tira um módulo; no mínimo, nada.
    pub fn menos(&mut self) {
        if self.pode_menos() {
            self.modulos -= 1;
        }
    }

    /// Põe um módulo; no máximo, nada.
    pub fn mais(&mut self) {
        if self.pode_mais() {
            self.modulos += 1;
        }
    }

    /// A posição, em `frases()`, da frase da pergunta (a que vai em negrito): 2 com o refilo, senão 1.
    pub fn indice_da_pergunta(&self) -> usize {
        1 + usize::from(self.oferta.cada_ate.is_some())
    }

    /// As frases da pergunta, na ordem: o total e o limite; "Contando o refilo..." (só com
    /// `cada_ate`); a pergunta com as larguras; o limite do padrão (só com `sem_aviso`); e a ferragem
    /// de união, que ainda não é gerada.
    pub fn frases(&self) -> Vec<String> {
        let oferta = &self.oferta;
        let mut frases = vec![modulos_em_texto::frase_do_total(
            oferta.total.mm(),
            &oferta.limite,
        )];
        if let Some(cada) = oferta.cada_ate {
            frases.push(modulos_em_texto::frase_do_maximo(cada.mm()));
        }
        frases.push(self.pergunta());
        if let Some(n) = oferta.sem_aviso {
            frases.push(self.frase_do_padrao(n));
        }
        frases.push(modulos_em_texto::UNIAO_NAO_GERADA.to_owned());
        frases
    }

    /// "2 módulos".
    pub fn contagem(&self) -> String {
        modulos_em_texto::quantos_modulos(self.modulos)
    }

    /// "Inserir 2 módulos de 1500 mm" (com todas as larguras iguais no texto); senão "Inserir 3 módulos".
    pub fn inserir(&self) -> String {
        let textos: Vec<String> = self
            .oferta
            .larguras(self.modulos)
            .into_iter()
            .map(|m| modulos_em_texto::numero_mm(m.mm()))
            .collect();
        let quantos = modulos_em_texto::quantos_modulos(self.modulos);
        match textos.first() {
            Some(primeira) if textos.iter().all(|t| t == primeira) => {
                format!("Inserir {quantos} de {primeira} mm")
            }
            _ => format!("Inserir {quantos}"),
        }
    }

    /// "Dividir em 2 módulos de 1500 mm?" e as variantes de `com_as_larguras`.
    fn pergunta(&self) -> String {
        let larguras: Vec<f64> = self
            .oferta
            .larguras(self.modulos)
            .into_iter()
            .map(Medida::mm)
            .collect();
        let inicio = format!(
            "Dividir em {}",
            modulos_em_texto::quantos_modulos(self.modulos)
        );
        modulos_em_texto::com_as_larguras(&inicio, &larguras)
    }

    /// A frase do limite do padrão para `n` módulos (ver `frase_do_padrao` em `chapas`).
    fn frase_do_padrao(&self, n: u32) -> String {
        let larguras: Vec<f64> = self
            .oferta
            .larguras(n)
            .into_iter()
            .map(Medida::mm)
            .collect();
        modulos_em_texto::frase_do_padrao(n, self.modulos, &larguras, self.quem())
    }

    /// Quem o padrão deixa dentro do limite: as portas, as prateleiras ou as duas. Sem porta nem
    /// prateleira não há o que avisar (a oferta não traz `sem_aviso`); o caso cai nas duas.
    fn quem(&self) -> &'static str {
        match (self.oferta.com_porta, self.oferta.com_prateleira) {
            (true, false) => "as portas ficam",
            (false, true) => "as prateleiras ficam",
            _ => "portas e prateleiras ficam",
        }
    }
}

#[derive(Clone, Debug)]
pub struct EstadoDeInsercao {
    pub aberta: bool,
    partida: PontoDePartida,
    /// O tipo de cada ferragem de canto do catálogo (código e tipo): o campo da ferragem de canto
    /// marca a primeira do tipo do ponto escolhido ([`Self::atualizar_ferragem_de_canto`]).
    tipos_de_canto: Vec<(String, TipoFerragemDeCanto)>,
    /// A família (aba) que o seletor mostra; é a do ponto escolhido, salvo quando a pessoa troca
    /// de aba (ver [`Self::escolher_familia`]).
    familia: FamiliaDePartida,
    nome: String,
    campos: Vec<Campo>,
    erro: String,
    /// Os ambientes que o campo "Ambiente" oferece, na ordem de exibição, com o nome que a janela
    /// mostra (ver [`opcoes_de_ambiente`]). Vazio se o projeto não tem ambiente: a inserção cria o
    /// "Ambiente 1", como sempre.
    ambientes: Vec<(Id<Ambiente>, String)>,
    /// O índice escolhido em `ambientes`.
    ambiente: usize,
    /// A pergunta "Dividir em módulos?", quando o pedido é mais largo que a chapa e se divide.
    dividindo: Option<PerguntaDeInsercao>,
}

impl Default for EstadoDeInsercao {
    fn default() -> Self {
        EstadoDeInsercao {
            aberta: false,
            partida: PontoDePartida::Balcao,
            tipos_de_canto: Vec::new(),
            familia: PontoDePartida::Balcao.familia(),
            nome: String::new(),
            campos: Vec::new(),
            erro: String::new(),
            ambientes: Vec::new(),
            ambiente: 0,
            dividindo: None,
        }
    }
}

/// Os ambientes do projeto na ordem de exibição (`Ambiente::ordem`, e o da lista no empate), com o
/// nome que o campo mostra. Dois com o mesmo nome se distinguem pelo nível ("Sala · Térreo"); se
/// ainda empatam, pelo código.
pub fn opcoes_de_ambiente(projeto: &Projeto) -> Vec<(Id<Ambiente>, String)> {
    let mut ambientes: Vec<(Id<Ambiente>, &Ambiente)> = projeto.ambientes().iter().collect();
    ambientes.sort_by_key(|(_, a)| a.ordem);
    let mut contagem: HashMap<&str, usize> = HashMap::new();
    for (_, a) in &ambientes {
        *contagem.entry(a.nome.as_str()).or_insert(0) += 1;
    }
    let mut rotulos: Vec<String> = ambientes
        .iter()
        .map(|(_, a)| {
            if contagem[a.nome.as_str()] < 2 {
                return a.nome.clone();
            }
            let nivel = a
                .nivel
                .and_then(|n| projeto.obter(n))
                .map_or_else(|| "sem nível".to_owned(), |n| n.nome.clone());
            format!("{} · {nivel}", a.nome)
        })
        .collect();
    // Só para o caso raro de o nível ter o mesmo nome também: o código desempata.
    let mut vistos: HashMap<String, usize> = HashMap::new();
    for rotulo in &rotulos {
        *vistos.entry(rotulo.clone()).or_insert(0) += 1;
    }
    for (rotulo, (_, a)) in rotulos.iter_mut().zip(&ambientes) {
        if vistos[rotulo.as_str()] > 1 {
            *rotulo = format!("{rotulo} (código {})", a.codigo);
        }
    }
    ambientes
        .into_iter()
        .zip(rotulos)
        .map(|((id, _), rotulo)| (id, rotulo))
        .collect()
}

pub(crate) fn texto_do(codigo: &str, nome: &str) -> String {
    if nome.is_empty() || nome == codigo {
        codigo.to_owned()
    } else {
        format!("{codigo} · {nome}")
    }
}

impl EstadoDeInsercao {
    /// Abre o diálogo com a escolha de partida: a primeira chapa para caixa e frente, a mais
    /// fina para o fundo, a primeira fita e a primeira ferragem de cada tipo (menos o parafuso
    /// de montagem, que a junção padrão não usa). A corrediça das gavetas também começa na
    /// primeira telescópica; [`Self::preferir_corredica`] a troca pela que o projeto já usa.
    pub fn abrir(&mut self, catalogo: &CatalogoDaEmpresa) {
        self.tipos_de_canto = catalogo
            .itens
            .iter()
            .filter_map(|i| match &i.regra {
                RegraFuracao::FerragemDeCanto(r) => Some((i.codigo.clone(), r.tipo)),
                _ => None,
            })
            .collect();
        self.campos = campos_do_catalogo(catalogo);
        self.atualizar_ferragem_de_canto();
        self.nome.clear();
        self.erro.clear();
        self.ambientes.clear();
        self.ambiente = 0;
        self.dividindo = None;
        self.aberta = true;
    }

    /// A pergunta "Dividir em módulos?", se está aberta.
    pub fn pergunta(&self) -> Option<&PerguntaDeInsercao> {
        self.dividindo.as_ref()
    }

    /// Volta da pergunta para os campos, com o que foi digitado.
    pub fn voltar_dos_modulos(&mut self) {
        self.dividindo = None;
    }

    /// Tira um módulo da pergunta (no mínimo, nada). Sem pergunta, nada.
    pub fn menos_modulos(&mut self) {
        if let Some(p) = self.dividindo.as_mut() {
            p.menos();
        }
    }

    /// Põe um módulo na pergunta (no máximo, nada). Sem pergunta, nada.
    pub fn mais_modulos(&mut self) {
        if let Some(p) = self.dividindo.as_mut() {
            p.mais();
        }
    }

    /// Repõe a lista de ambientes do campo: o inicial (o do móvel selecionado) se está na lista,
    /// senão o primeiro (o de menor ordem).
    pub fn definir_ambientes(
        &mut self,
        ambientes: Vec<(Id<Ambiente>, String)>,
        inicial: Option<Id<Ambiente>>,
    ) {
        self.ambiente = inicial
            .and_then(|i| ambientes.iter().position(|(id, _)| *id == i))
            .unwrap_or(0);
        self.ambientes = ambientes;
    }

    /// Passa para o ambiente seguinte (`+1`) ou anterior (`-1`), dando a volta. Sem dois ambientes
    /// não muda nada.
    pub fn ciclar_ambiente(&mut self, passo: i32) {
        if self.dividindo.is_some() {
            return;
        }
        let n = self.ambientes.len();
        if n < 2 {
            return;
        }
        self.ambiente = (self.ambiente as i64 + i64::from(passo)).rem_euclid(n as i64) as usize;
    }

    /// O ambiente escolhido para o móvel, ou `None` se o projeto não tem ambiente.
    pub fn ambiente_escolhido(&self) -> Option<Id<Ambiente>> {
        self.ambientes.get(self.ambiente).map(|(id, _)| *id)
    }

    /// O campo "Ambiente" como a janela mostra. Sem ambiente no projeto, diz que será criado e não
    /// troca.
    pub fn campo_ambiente(&self) -> CampoTela {
        let (valor, pode_trocar) = match self.ambientes.get(self.ambiente) {
            Some((_, rotulo)) => (rotulo.clone(), self.ambientes.len() > 1),
            None => ("(será criado ao inserir)".to_owned(), false),
        };
        CampoTela {
            rotulo: "Ambiente".to_owned(),
            valor,
            pode_trocar,
        }
    }

    /// Marca no campo da ferragem de canto a primeira do catálogo com o tipo do ponto escolhido
    /// (carrossel ou canto mágico); nenhuma se o ponto não leva ferragem de canto ou o catálogo não
    /// tem essa. As opções são todas as ferragens de canto: escolher outro tipo a mão é recusado
    /// na inserção.
    fn atualizar_ferragem_de_canto(&mut self) {
        let tipo = self.partida.ferragem_de_canto();
        let tipos = &self.tipos_de_canto;
        let Some(c) = self.campos.get_mut(FERRAGEM_DE_CANTO) else {
            return;
        };
        c.atual = tipo.and_then(|t| {
            c.opcoes
                .iter()
                .position(|(codigo, _)| tipos.iter().any(|(k, kt)| k == codigo && *kt == t))
        });
    }

    /// Marca no campo da corrediça a que o projeto já usa (decisão F1). Se o catálogo a tem
    /// (mesmo código), é a opção dele que fica marcada; se não tem (foi tirada do catálogo ou
    /// a planilha mudou), ela entra como mais uma opção, "(do projeto)", e vem marcada: a
    /// sessão reaproveita a cópia do projeto em vez de criar outra com código diferente.
    pub fn preferir_corredica(&mut self, codigo: &str, nome: &str) {
        let Some(c) = self.campos.get_mut(CORREDICA) else {
            return;
        };
        let i = match c.opcoes.iter().position(|(cod, _)| cod == codigo) {
            Some(i) => i,
            None => {
                c.opcoes.push((
                    codigo.to_owned(),
                    format!("{} (do projeto)", texto_do(codigo, nome)),
                ));
                c.opcoes.len() - 1
            }
        };
        c.atual = Some(i);
    }

    pub fn fechar(&mut self) {
        self.aberta = false;
        self.erro.clear();
        self.dividindo = None;
    }

    pub fn partida(&self) -> PontoDePartida {
        self.partida
    }

    /// A família que o seletor mostra.
    pub fn familia(&self) -> FamiliaDePartida {
        self.familia
    }

    /// Os pontos da família que o seletor mostra, com o índice de cada um em
    /// `PontoDePartida::TODOS` (é esse índice que `escolher_partida` recebe).
    pub fn pontos_da_familia(&self) -> Vec<(usize, PontoDePartida)> {
        PontoDePartida::TODOS
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, p)| p.familia() == self.familia)
            .collect()
    }

    /// Escolhe o ponto pelo índice em `PontoDePartida::TODOS`; a família passa a ser a dele.
    pub fn escolher_partida(&mut self, i: usize) {
        if self.dividindo.is_some() {
            return;
        }
        if let Some(p) = PontoDePartida::TODOS.get(i) {
            self.partida = *p;
            self.familia = p.familia();
            self.atualizar_ferragem_de_canto();
        }
    }

    /// Troca de aba. Se o ponto escolhido já é da família, ele fica; senão vai o primeiro da
    /// família.
    pub fn escolher_familia(&mut self, i: usize) {
        if self.dividindo.is_some() {
            return;
        }
        let Some(familia) = FamiliaDePartida::TODAS.get(i).copied() else {
            return;
        };
        self.familia = familia;
        if self.partida.familia() != familia
            && let Some(p) = PontoDePartida::TODOS
                .iter()
                .copied()
                .find(|p| p.familia() == familia)
        {
            self.partida = p;
            self.atualizar_ferragem_de_canto();
        }
    }

    pub fn definir_nome(&mut self, nome: &str) {
        if self.dividindo.is_some() {
            return;
        }
        self.nome = nome.to_owned();
    }

    /// As larguras digitadas dos trechos A, B e C (em mm), na ordem; campo vazio = a de fábrica
    /// (`None`). Os trechos que o ponto não tem chegam vazios e a sessão os ignora. O rótulo do
    /// erro é o do campo que o ponto mostra (o A é "Largura" no reto).
    pub fn larguras(&self, textos: [&str; 3]) -> Result<[Option<Medida>; 3], String> {
        let rotulos = [self.rotulo_da_largura(), "Largura B", "Largura C"];
        let mut larguras = [None; 3];
        for (i, rotulo) in rotulos.into_iter().enumerate() {
            let texto = textos[i].trim();
            if !texto.is_empty() {
                larguras[i] = Some(medida_positiva(texto).map_err(|e| format!("{rotulo}: {e}"))?);
            }
        }
        Ok(larguras)
    }

    /// O rótulo do campo da largura: "Largura A" nos pontos com mais de um trecho.
    pub fn rotulo_da_largura(&self) -> &'static str {
        if self.partida.trechos() > 1 {
            "Largura A"
        } else {
            "Largura"
        }
    }

    /// As medidas digitadas no diálogo (altura e profundidade da caixa, em mm); campo vazio fica
    /// com a medida de fábrica do ponto de partida (`None`). A largura de cada trecho não passa
    /// por aqui: vai no pedido. A fonte do texto é o que o campo mostra na hora de confirmar.
    fn medidas(textos: [&str; 2]) -> Result<[Option<Medida>; 2], String> {
        let mut medidas = [None; 2];
        for (i, rotulo) in ["Altura", "Profundidade"].into_iter().enumerate() {
            let texto = textos[i].trim();
            if !texto.is_empty() {
                medidas[i] = Some(medida_positiva(texto).map_err(|e| format!("{rotulo}: {e}"))?);
            }
        }
        Ok(medidas)
    }

    pub fn erro(&self) -> &str {
        &self.erro
    }

    pub fn definir_erro(&mut self, erro: impl Into<String>) {
        self.erro = erro.into();
    }

    /// O catálogo não tem uma chapa sequer: não há com o que montar o móvel.
    pub fn sem_chapas(&self) -> bool {
        self.campos.get(CAIXA).is_none_or(|c| c.opcoes.is_empty())
    }

    /// O aviso que o diálogo mostra junto dos botões quando não há chapas no catálogo; vazio se há.
    pub fn aviso_sem_chapas(&self) -> &'static str {
        if self.sem_chapas() {
            "O catálogo da empresa está sem chapas, e o móvel sai delas. Cancele e traga a sua planilha em Móveis > Catálogo da empresa."
        } else {
            ""
        }
    }

    /// Passa para a opção seguinte (`+1`) ou anterior (`-1`) do campo. Os campos opcionais têm
    /// "(nenhum)" entre a última e a primeira opção.
    pub fn ciclar(&mut self, campo: usize, passo: i32) {
        if self.dividindo.is_some() {
            return;
        }
        if let Some(c) = self.campos.get_mut(campo) {
            c.ciclar(passo);
        }
    }

    pub fn campos(&self) -> Vec<CampoTela> {
        self.campos
            .iter()
            .map(|c| CampoTela {
                rotulo: c.rotulo.to_owned(),
                valor: c.texto(),
                pode_trocar: c.pode_trocar(),
            })
            .collect()
    }

    /// O rótulo do campo da altura: "Altura total (com pés)" só quando a partida escolhida tem
    /// pés ou rodapé (a altura digitada é a do piso ao topo, decisão F7); nos outros, a caixa
    /// toda é a altura e o rótulo é só "Altura".
    pub fn rotulo_da_altura(&self) -> &'static str {
        if self.partida.tem_pes() {
            "Altura total (com pés)"
        } else {
            "Altura"
        }
    }

    /// O pedido para a sessão, ou a razão de ainda não dar.
    pub fn pedido(&self) -> Result<PedidoDeInsercao, String> {
        let codigo = |i: usize| -> Option<String> {
            let c = self.campos.get(i)?;
            c.atual.map(|a| c.opcoes[a].0.clone())
        };
        let exigido = |i: usize| -> Result<String, String> {
            codigo(i).ok_or_else(|| {
                format!(
                    "Escolha a {}. Importe o catálogo da empresa se ela não aparece.",
                    self.campos[i].rotulo.to_lowercase()
                )
            })
        };
        if self.campos.is_empty() {
            return Err("O catálogo da empresa está vazio. Importe a planilha primeiro.".into());
        }
        let nome = self.nome.trim();
        // Gaveteiro e balcão misto não saem sem corrediça (decisão F1).
        let corredica = codigo(CORREDICA);
        if self.partida.usa_corredica() && corredica.is_none() {
            return Err(format!(
                "Escolha a corrediça das gavetas para inserir o {}. Importe o catálogo da \
                 empresa se não há corrediça telescópica nele.",
                self.partida.nome().to_lowercase()
            ));
        }
        // O roupeiro de correr não sai sem trilho (o motor avisaria "item ausente").
        let trilho = codigo(TRILHO);
        if self.partida.usa_correr() && trilho.is_none() {
            return Err(format!(
                "Escolha o trilho das portas de correr para inserir o {}. Importe o catálogo \
                 da empresa se não há item com a regra \"trilho\" nele.",
                self.partida.nome().to_lowercase()
            ));
        }
        // A dobradiça de ligação (porta em L) e a ferragem de canto (carrossel ou canto mágico) são
        // obrigatórias nos pontos que as levam; a sessão confere o tipo.
        let ligacao = codigo(LIGACAO);
        if self.partida.usa_ligacao() && ligacao.is_none() {
            return Err(format!(
                "Escolha a dobradiça de ligação para inserir o {}. Importe o catálogo da \
                 empresa se não há item com a regra \"dobradiça de ligação\" nele.",
                self.partida.nome().to_lowercase()
            ));
        }
        let ferragem_de_canto = codigo(FERRAGEM_DE_CANTO);
        if self.partida.ferragem_de_canto().is_some() && ferragem_de_canto.is_none() {
            return Err(format!(
                "Escolha a ferragem de canto para inserir o {}. Importe o catálogo da empresa \
                 se não há ferragem de canto do tipo certo nele.",
                self.partida.nome().to_lowercase()
            ));
        }
        Ok(PedidoDeInsercao {
            partida: self.partida,
            nome: if nome.is_empty() {
                None
            } else {
                Some(nome.to_owned())
            },
            ambiente: self.ambiente_escolhido(),
            material_caixa: exigido(CAIXA)?,
            material_fundo: exigido(FUNDO)?,
            material_frente: exigido(FRENTE)?,
            fita_caixa: codigo(FITA_CAIXA),
            fita_frente: codigo(FITA_FRENTE),
            minifix: codigo(MINIFIX),
            cavilha: codigo(CAVILHA),
            parafuso: codigo(PARAFUSO),
            suporte_prateleira: codigo(SUPORTE),
            dobradica: codigo(DOBRADICA),
            puxador: codigo(PUXADOR),
            pistao: codigo(PISTAO),
            trilho,
            roldanas: codigo(ROLDANAS),
            ligacao,
            ferragem_de_canto,
            corredica,
            larguras: [None; 3],
        })
    }
}

fn e_minifix(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Minifix(_))
}
fn e_cavilha(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Cavilha(_))
}
fn e_parafuso(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::ParafusoMontagem(_))
}
fn e_suporte(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::SuportePrateleira(_))
}
fn e_dobradica(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::DobradicaCaneco(_))
}
fn e_puxador(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Puxador(_))
}
fn e_corredica(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::CorredicaTelescopica(_))
}
fn e_pistao(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Pistao(_))
}
fn e_trilho(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Trilho(_))
}
fn e_roldanas(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::SemUsinagem)
}
fn e_ligacao(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::DobradicaDeLigacao(_))
}
fn e_ferragem_de_canto(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::FerragemDeCanto(_))
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{CampoInserirUi, Estado, InserirUi, Janela};

/// Confere o que a pessoa digitou e insere. Devolve o móvel que ficou selecionado e as pendências dele,
/// quando inseriu. Se o pedido é mais largo que a chapa e se divide em módulos, não insere: abre a
/// pergunta "Dividir em módulos?" (`None`). Erro: fica no diálogo, com o campo que falhou.
/// `textos` é a largura A, a altura, a profundidade, a largura B e a largura C, como digitadas.
fn confirmar(
    insercao: &mut EstadoDeInsercao,
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    textos: [&str; 5],
    agora: Instant,
) -> Option<(Id<Movel>, Vec<String>)> {
    let [largura_a, altura, profundidade, largura_b, largura_c] = textos;
    let mut pedido = match insercao.pedido() {
        Ok(p) => p,
        Err(erro) => {
            insercao.definir_erro(erro);
            return None;
        }
    };
    // As larguras dos trechos vão no pedido; a altura e a profundidade, nas medidas. Só contam os
    // trechos do ponto escolhido: um B digitado num L, depois trocado por um ponto reto, não barra a
    // inserção.
    let trechos = insercao.partida().trechos();
    let texto_b = if trechos > 1 { largura_b } else { "" };
    let texto_c = if trechos > 2 { largura_c } else { "" };
    pedido.larguras = match insercao.larguras([largura_a, texto_b, texto_c]) {
        Ok(larguras) => larguras,
        Err(erro) => {
            insercao.definir_erro(erro);
            return None;
        }
    };
    let medidas = match EstadoDeInsercao::medidas([altura, profundidade]) {
        Ok(medidas) => medidas,
        Err(erro) => {
            insercao.definir_erro(erro);
            return None;
        }
    };
    match sessao.oferta_de_insercao(&pedido, catalogo, medidas) {
        Err(erro) => {
            sessao.definir_mensagem(format!("Não foi possível inserir o móvel: {erro}"));
            insercao.definir_erro(format!("Não foi possível inserir: {erro}"));
            None
        }
        Ok(Some(oferta)) => {
            insercao.erro.clear();
            insercao.dividindo = Some(PerguntaDeInsercao::nova(oferta, pedido, medidas, agora));
            None
        }
        // Um móvel só: o primeiro do cômodo nasce encostado no canto mais perto.
        Ok(None) => match sessao.inserir_primeiro_no_canto(&pedido, catalogo, medidas) {
            Ok((movel, resultado)) => {
                insercao.fechar();
                let pendencias = resultado
                    .pendencias()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                Some((movel, pendencias))
            }
            // A sessão já deixou a frase na barra de status; o diálogo mostra também.
            Err(erro) => {
                insercao.definir_erro(format!("Não foi possível inserir: {erro}"));
                None
            }
        },
    }
}

/// Insere os módulos da pergunta, com o número escolhido, do pedido e das medidas guardados. Antes de
/// `ESPERA_DA_PERGUNTA` desde que a pergunta abriu, não faz nada (clique duplo). Deu certo: fecha a
/// janela e devolve o primeiro módulo com as pendências dele. Falhou: a pergunta sai e a frase "Não foi
/// possível inserir: ..." fica no erro, com os campos como estavam.
fn inserir_modulos(
    insercao: &mut EstadoDeInsercao,
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    agora: Instant,
) -> Option<(Id<Movel>, Vec<String>)> {
    let pergunta = insercao.dividindo.as_ref()?;
    if agora.saturating_duration_since(pergunta.aberta_em) < ESPERA_DA_PERGUNTA {
        return None;
    }
    let (pedido, medidas, modulos) = (pergunta.pedido.clone(), pergunta.medidas, pergunta.modulos);
    match sessao.inserir_em_modulos(&pedido, catalogo, medidas, modulos) {
        Ok(inseridos) => {
            let primeiro = inseridos.modulos.into_iter().next();
            insercao.fechar();
            primeiro.map(|(movel, resultado)| {
                let pendencias = resultado
                    .pendencias()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                (movel, pendencias)
            })
        }
        Err(erro) => {
            insercao.dividindo = None;
            insercao.definir_erro(format!("Não foi possível inserir: {erro}"));
            None
        }
    }
}

/// Os textos num modelo de strings do Slint.
fn textos_do_slint(textos: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        textos
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

/// A largura que a última medida da fita sugere para o móvel e a folga descontada dela, ambas
/// em mm e como texto de campo ("1995,0" e "5,0"); a largura vem vazia se não há medida servível
/// (ver [`Sessao::largura_de_encaixe`]).
fn referencia_da_fita(sessao: &Sessao) -> (String, String) {
    let texto = |mm: f64| format!("{mm:.1}").replace('.', ",");
    match sessao.largura_de_encaixe() {
        Some(largura) => (texto(largura), texto(sessao.folga_de_encaixe())),
        None => (String::new(), String::new()),
    }
}

/// Copia o estado do diálogo para a janela.
pub fn espelhar(app: &Janela, i: &EstadoDeInsercao) {
    let ui = app.global::<InserirUi>();
    ui.set_aberta(i.aberta);
    if !i.aberta {
        return;
    }
    // A pergunta "Dividir em módulos?" cobre os campos (que continuam lá, para "Voltar").
    match i.pergunta() {
        Some(p) => {
            ui.set_dividindo(true);
            ui.set_frases_modulos(textos_do_slint(p.frases()));
            ui.set_indice_da_pergunta(p.indice_da_pergunta() as i32);
            ui.set_contagem_modulos(p.contagem().into());
            ui.set_inserir_modulos(p.inserir().into());
            ui.set_pode_menos_modulos(p.pode_menos());
            ui.set_pode_mais_modulos(p.pode_mais());
        }
        None => ui.set_dividindo(false),
    }
    ui.set_familias(ModelRc::new(VecModel::from(
        FamiliaDePartida::TODAS
            .iter()
            .map(|f| SharedString::from(f.nome()))
            .collect::<Vec<_>>(),
    )));
    ui.set_familia(
        FamiliaDePartida::TODAS
            .iter()
            .position(|f| *f == i.familia())
            .unwrap_or(0) as i32,
    );
    // Só os pontos da família atual; cada um com o índice global, que é o que a escolha usa.
    let pontos = i.pontos_da_familia();
    ui.set_partidas(ModelRc::new(VecModel::from(
        pontos
            .iter()
            .map(|(_, p)| SharedString::from(p.nome()))
            .collect::<Vec<_>>(),
    )));
    ui.set_partidas_indices(ModelRc::new(VecModel::from(
        pontos.iter().map(|(k, _)| *k as i32).collect::<Vec<_>>(),
    )));
    ui.set_partida(
        PontoDePartida::TODOS
            .iter()
            .position(|p| *p == i.partida())
            .unwrap_or(0) as i32,
    );
    ui.set_campos(ModelRc::new(VecModel::from(
        i.campos()
            .into_iter()
            .map(|c| CampoInserirUi {
                rotulo: c.rotulo.into(),
                valor: c.valor.into(),
                pode_trocar: c.pode_trocar,
            })
            .collect::<Vec<_>>(),
    )));
    let ambiente = i.campo_ambiente();
    ui.set_campo_ambiente(CampoInserirUi {
        rotulo: ambiente.rotulo.into(),
        valor: ambiente.valor.into(),
        pode_trocar: ambiente.pode_trocar,
    });
    ui.set_erro(i.erro().into());
    ui.set_rotulo_altura(i.rotulo_da_altura().into());
    ui.set_rotulo_largura(i.rotulo_da_largura().into());
    ui.set_trechos(i.partida().trechos() as i32);
    ui.set_sem_chapas(i.sem_chapas());
    ui.set_aviso_sem_chapas(i.aviso_sem_chapas().into());
}

/// Repõe a lista de ambientes do campo com os do projeto. O inicial é o ambiente do móvel
/// selecionado (se há um só); sem seleção, o de menor ordem.
fn ambientes_da_insercao(insercao: &mut EstadoDeInsercao, sessao: &Sessao) {
    let projeto: &Projeto = sessao.projeto();
    let inicial = sessao
        .movel_unico_selecionado()
        .and_then(|m| projeto.obter(m))
        .map(|m| m.ambiente);
    insercao.definir_ambientes(opcoes_de_ambiente(projeto), inicial);
}

/// Liga os callbacks do diálogo.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<InserirUi>();

    fn mudar(ctx: &Ctx, f: impl FnOnce(&mut Estado)) {
        ctx.com_estado_e_janela(|app, e| {
            f(e);
            espelhar(app, &e.insercao);
            crate::redesenhar(app, e);
        });
    }

    // Só em compilações de teste (capturas de tela sob Xvfb, onde ninguém clica):
    // `AXIORDOS_TESTE_INSERIR=abrir` abre o diálogo; `=inserir` insere o móvel de partida;
    // `=abrir_l` abre o diálogo já no balcão em L (a captura do diálogo com "Largura A/B");
    // `=abrir_modulos` abre o diálogo com a pergunta do balcão de 3000 mm.
    if cfg!(debug_assertions)
        && let Some(modo) = std::env::var_os("AXIORDOS_TESTE_INSERIR")
    {
        let inserir_ja = modo == "inserir";
        let abrir_modulos = modo == "abrir_modulos";
        let em_l = modo == "abrir_l";
        // `=abrir_f<N>`: abre o diálogo já na família N (capturas das famílias com nomes longos).
        let familia = modo
            .to_str()
            .and_then(|m| m.strip_prefix("abrir_f"))
            .and_then(|n| n.parse::<usize>().ok());
        // As larguras B e C ficam no global do Slint: limpa-as como a janela de verdade faz ao abrir.
        ui.set_largura_b_texto("".into());
        ui.set_largura_c_texto("".into());
        mudar(ctx, |e| {
            e.insercao.abrir(e.catalogo.catalogo());
            ambientes_da_insercao(&mut e.insercao, &e.projeto.sessao);
            if let Some(f) = familia {
                e.insercao.escolher_familia(f);
            }
            if em_l
                && let Some(i) = PontoDePartida::TODOS
                    .iter()
                    .position(|p| *p == PontoDePartida::BalcaoEmL)
            {
                e.insercao.escolher_partida(i);
            }
            if let Some(corredica) = e.projeto.sessao.corredica_do_projeto() {
                e.insercao
                    .preferir_corredica(&corredica.codigo, &corredica.nome);
            }
            if abrir_modulos {
                let textos = ["3000", "", "", "", ""];
                confirmar(
                    &mut e.insercao,
                    &mut e.projeto.sessao,
                    e.catalogo.catalogo(),
                    textos,
                    Instant::now(),
                );
            }
            if inserir_ja
                && let Ok(p) = e.insercao.pedido()
                && e.projeto
                    .sessao
                    .inserir_movel_de_partida(&p, e.catalogo.catalogo())
                    .is_ok()
            {
                e.insercao.fechar();
                e.projeto.sessao.enquadrar_selecao();
            }
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.insercao.abrir(e.catalogo.catalogo());
                ambientes_da_insercao(&mut e.insercao, &e.projeto.sessao);
                // As larguras B e C são do global do Slint, não do estado: abrir o diálogo as
                // limpa (senão uma B de inserção anterior reaparece, M4 da revisão do F2b-2).
                let ui = app.global::<InserirUi>();
                ui.set_largura_b_texto("".into());
                ui.set_largura_c_texto("".into());
                // A corrediça que o projeto já usa vem marcada no campo.
                if let Some(corredica) = e.projeto.sessao.corredica_do_projeto() {
                    e.insercao
                        .preferir_corredica(&corredica.codigo, &corredica.nome);
                }
                let (referencia, folga) = referencia_da_fita(&e.projeto.sessao);
                ui.set_referencia(referencia.into());
                ui.set_referencia_folga(folga.into());
                espelhar(app, &e.insercao);
                crate::redesenhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || mudar(&ctx, |e| e.insercao.fechar()));
    }
    {
        let ctx = ctx.clone();
        ui.on_ciclar_ambiente(move |passo| {
            mudar(&ctx, |e| e.insercao.ciclar_ambiente(passo));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_partida(move |i| {
            mudar(&ctx, |e| e.insercao.escolher_partida(i.max(0) as usize));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher_familia(move |i| {
            mudar(&ctx, |e| e.insercao.escolher_familia(i.max(0) as usize));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_ciclar(move |campo, passo| {
            mudar(&ctx, |e| e.insercao.ciclar(campo.max(0) as usize, passo));
        });
    }
    {
        let ctx = ctx.clone();
        // O nome digitado não precisa redesenhar o diálogo: só guarda o texto.
        ui.on_nome_editado(move |texto| {
            if let Ok(mut e) = ctx.estado.try_borrow_mut() {
                e.insercao.definir_nome(texto.as_str());
            }
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar(
            move |largura_a, altura, profundidade, largura_b, largura_c| {
                mudar(&ctx, |e| {
                    let textos = [
                        largura_a.as_str(),
                        altura.as_str(),
                        profundidade.as_str(),
                        largura_b.as_str(),
                        largura_c.as_str(),
                    ];
                    if let Some((movel, pendencias)) = confirmar(
                        &mut e.insercao,
                        &mut e.projeto.sessao,
                        e.catalogo.catalogo(),
                        textos,
                        Instant::now(),
                    ) {
                        e.projeto.sessao.enquadrar_selecao();
                        // As pendências do motor vão para o painel do móvel que ficou
                        // selecionado, como numa edição.
                        e.painel_movel.mostrar_pendencias(movel, pendencias);
                    }
                });
            },
        );
    }
    {
        let ctx = ctx.clone();
        ui.on_menos_modulos(move || mudar(&ctx, |e| e.insercao.menos_modulos()));
    }
    {
        let ctx = ctx.clone();
        ui.on_mais_modulos(move || mudar(&ctx, |e| e.insercao.mais_modulos()));
    }
    {
        let ctx = ctx.clone();
        ui.on_voltar_dos_modulos(move || mudar(&ctx, |e| e.insercao.voltar_dos_modulos()));
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar_modulos(move || {
            mudar(&ctx, |e| {
                if let Some((movel, pendencias)) = inserir_modulos(
                    &mut e.insercao,
                    &mut e.projeto.sessao,
                    e.catalogo.catalogo(),
                    Instant::now(),
                ) {
                    e.projeto.sessao.enquadrar_selecao();
                    e.painel_movel.mostrar_pendencias(movel, pendencias);
                }
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{ItemFerragem, Material, Medida, TipoMaterial};

    fn chapa(codigo: &str, esp: i32) -> Material {
        Material {
            nome: format!("MDF {esp}"),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(esp * 10),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    fn fita(codigo: &str) -> Material {
        Material {
            nome: "Fita".into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: Medida::de_decimos(220),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
        ItemFerragem {
            forma: Default::default(),
            nome: codigo.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: "ferragem".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        }
    }

    fn catalogo() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("B18", 18),
                chapa("B06", 6),
                chapa("M18", 18),
                fita("F1"),
            ],
            itens: vec![
                item("MINIFIX", RegraFuracao::minifix()),
                item("CAVILHA", RegraFuracao::cavilha()),
                item("SUPORTE", RegraFuracao::suporte_prateleira()),
                item("DOB", RegraFuracao::dobradica_caneco()),
                item("PUX", RegraFuracao::puxador()),
                item("COR", RegraFuracao::corredica_telescopica()),
                item("PIS", RegraFuracao::pistao()),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    /// Uma sala de 4000 × 3000 (eixos no centro das paredes de 150), vazia, com um ambiente.
    fn sala_vazia_4000() -> Sessao {
        let mut p = Projeto::novo("Inserir");
        p.transacao("Sala", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let cantos = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)];
            for i in 0..4 {
                tx.inserir(modelo::Parede {
                    ambiente,
                    nivel: None,
                    inicio: modelo::PontoPlanta::novo(cantos[i].0, cantos[i].1),
                    fim: modelo::PontoPlanta::novo(cantos[(i + 1) % 4].0, cantos[(i + 1) % 4].1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: modelo::LadoReferencia::Centro,
                    fase: modelo::Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok(())
        })
        .unwrap();
        Sessao::com_projeto(p)
    }

    /// O caminho da janela, com um balcão de 800 mm numa sala vazia: o móvel nasce encostado numa parede.
    #[test]
    fn a_insercao_da_janela_numa_sala_vazia_encosta_o_movel_no_canto() {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = sala_vazia_4000();
        let (m, _) = confirmar_com(&mut e, &mut s, &c, "800", Instant::now())
            .expect("o balcão de 800 entra sem pergunta");
        assert!(s.projeto().obter(m).unwrap().encostado_em.is_some());
    }

    #[test]
    fn abre_com_a_escolha_de_partida_e_gera_um_pedido_valido() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        assert!(e.aberta && !e.sem_chapas());
        assert_eq!(e.aviso_sem_chapas(), "", "com chapas, não há aviso");
        let p = e.pedido().unwrap();
        assert_eq!(p.partida, PontoDePartida::Balcao);
        assert_eq!(p.nome, None);
        assert_eq!(p.material_caixa, "B18");
        assert_eq!(p.material_fundo, "B06", "o fundo começa na chapa mais fina");
        assert_eq!(p.material_frente, "B18");
        assert_eq!(p.fita_caixa.as_deref(), Some("F1"));
        assert_eq!(p.minifix.as_deref(), Some("MINIFIX"));
        assert_eq!(
            p.parafuso, None,
            "a junção padrão não usa parafuso de montagem"
        );
        assert_eq!(p.dobradica.as_deref(), Some("DOB"));

        // E a sessão aceita o pedido: o móvel entra e fica selecionado.
        let mut s = Sessao::nova();
        let id = s.inserir_movel_de_partida(&p, &catalogo()).unwrap();
        assert!(s.parametros_do_movel(id).is_some());
    }

    #[test]
    fn o_dialogo_tem_o_campo_do_pistao_e_o_pedido_o_leva() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let campo = &e.campos()[PISTAO];
        assert_eq!(campo.rotulo, "Pistão (basculante)");
        assert_eq!(campo.valor, "PIS");
        assert_eq!(e.pedido().unwrap().pistao.as_deref(), Some("PIS"));
        // Opcional: PIS → nenhum → PIS.
        e.ciclar(PISTAO, 1);
        assert_eq!(e.campos()[PISTAO].valor, "(nenhum)");
        assert_eq!(e.pedido().unwrap().pistao, None);
        e.ciclar(PISTAO, 1);
        assert_eq!(e.pedido().unwrap().pistao.as_deref(), Some("PIS"));

        // Com o pedido, o aéreo basculante entra com os dois pistões e o item copiado.
        e.escolher_partida(
            PontoDePartida::TODOS
                .iter()
                .position(|p| *p == PontoDePartida::AereoBasculante)
                .unwrap(),
        );
        let pedido = e.pedido().unwrap();
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido, &catalogo()).unwrap();
        assert!(
            s.parametros_do_movel(m).unwrap().frentes[0]
                .pistao
                .is_some()
        );
        let pistoes = s
            .projeto()
            .ferragens_do_movel(m)
            .filter(|(_, f)| {
                f.chave()
                    .is_some_and(|k| k.tipo == modelo::TipoFerragem::Pistao)
            })
            .count();
        assert_eq!(pistoes, 2);

        // Catálogo sem pistão: o campo mostra que não há opção e o pedido segue sem ele.
        let sem = CatalogoDaEmpresa {
            itens: catalogo()
                .itens
                .into_iter()
                .filter(|i| i.codigo != "PIS")
                .collect(),
            ..catalogo()
        };
        let mut e = EstadoDeInsercao::default();
        e.abrir(&sem);
        assert_eq!(e.pedido().unwrap().pistao, None);
    }

    #[test]
    fn o_dialogo_tem_o_campo_da_corredica_e_ela_e_obrigatoria_nos_modulos_com_gavetas() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let campo = &e.campos()[CORREDICA];
        assert_eq!(campo.rotulo, "Corrediça (gavetas)");
        assert_eq!(campo.valor, "COR", "vem a primeira telescópica do catálogo");
        assert_eq!(e.pedido().unwrap().corredica.as_deref(), Some("COR"));

        // Tirando a corrediça (campo opcional na troca: COR → nenhum), o balcão segue, mas o
        // gaveteiro e o balcão misto não.
        e.ciclar(CORREDICA, 1);
        assert_eq!(e.campos()[CORREDICA].valor, "(nenhum)");
        assert_eq!(e.pedido().unwrap().corredica, None);
        for partida in [PontoDePartida::Gaveteiro, PontoDePartida::BalcaoMisto] {
            let i = PontoDePartida::TODOS
                .iter()
                .position(|p| *p == partida)
                .unwrap();
            e.escolher_partida(i);
            let erro = e.pedido().unwrap_err();
            assert!(
                erro.starts_with("Escolha a corrediça das gavetas"),
                "{erro}"
            );
            assert!(erro.contains(&partida.nome().to_lowercase()), "{erro}");
        }
        e.ciclar(CORREDICA, 1);
        assert_eq!(e.pedido().unwrap().corredica.as_deref(), Some("COR"));

        // Catálogo sem corrediça: o campo diz que não há opção, e só os módulos com gavetas
        // ficam sem pedido.
        let sem = CatalogoDaEmpresa {
            itens: catalogo()
                .itens
                .into_iter()
                .filter(|i| i.codigo != "COR")
                .collect(),
            ..catalogo()
        };
        let mut e = EstadoDeInsercao::default();
        e.abrir(&sem);
        assert_eq!(e.campos()[CORREDICA].valor, "(o catálogo não tem opções)");
        assert!(e.pedido().is_ok());
        e.escolher_partida(3); // Balcão gaveteiro
        assert!(e.pedido().is_err());
    }

    #[test]
    fn a_corredica_do_projeto_vem_marcada_e_o_pedido_gera_um_gaveteiro_com_ela() {
        let mut c = catalogo();
        c.itens
            .insert(0, item("COR-BARATA", RegraFuracao::corredica_telescopica()));
        let mut s = Sessao::nova();
        s.trazer_item_do_catalogo(&c, "COR").unwrap();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        // Sem a preferência, a primeira do catálogo.
        assert_eq!(e.campos()[CORREDICA].valor, "COR-BARATA");
        // Com a do projeto, a dela.
        let do_projeto = s.corredica_do_projeto().unwrap();
        e.preferir_corredica(&do_projeto.codigo, &do_projeto.nome);
        assert_eq!(e.campos()[CORREDICA].valor, "COR");
        assert!(e.campos()[CORREDICA].pode_trocar);
        e.escolher_partida(3);
        let m = s
            .inserir_movel_de_partida(&e.pedido().unwrap(), &c)
            .unwrap();
        assert!(s.parametros_do_movel(m).is_some());
        let corredicas = s
            .projeto()
            .itens_ferragem()
            .iter()
            .filter(|(_, i)| matches!(i.regra, RegraFuracao::CorredicaTelescopica(_)))
            .count();
        assert_eq!(corredicas, 1, "reaproveitou a cópia do projeto");
    }

    #[test]
    fn a_corredica_do_projeto_que_o_catalogo_nao_tem_e_oferecida_marcada() {
        let c = catalogo();
        let mut s = Sessao::nova();
        s.trazer_item_do_catalogo(&c, "COR").unwrap();
        // O catálogo de hoje tem outra corrediça, e não a do projeto.
        let mut hoje = catalogo();
        hoje.itens.retain(|i| i.codigo != "COR");
        hoje.itens
            .push(item("COR-NOVA", RegraFuracao::corredica_telescopica()));
        let mut e = EstadoDeInsercao::default();
        e.abrir(&hoje);
        assert_eq!(e.campos()[CORREDICA].valor, "COR-NOVA");
        let do_projeto = s.corredica_do_projeto().unwrap();
        e.preferir_corredica(&do_projeto.codigo, &do_projeto.nome);
        // Vem marcada e dita de onde é; a do catálogo continua ao alcance do ciclar.
        assert_eq!(e.campos()[CORREDICA].valor, "COR (do projeto)");
        assert_eq!(e.pedido().unwrap().corredica.as_deref(), Some("COR"));
        e.ciclar(CORREDICA, -1);
        assert_eq!(e.campos()[CORREDICA].valor, "COR-NOVA");
        e.ciclar(CORREDICA, 1);
        assert_eq!(e.campos()[CORREDICA].valor, "COR (do projeto)");
        // O pedido insere com a cópia do projeto, sem criar outra.
        e.escolher_partida(3);
        let m = s
            .inserir_movel_de_partida(&e.pedido().unwrap(), &hoje)
            .unwrap();
        assert!(s.parametros_do_movel(m).is_some());
        let corredicas = s
            .projeto()
            .itens_ferragem()
            .iter()
            .filter(|(_, i)| matches!(i.regra, RegraFuracao::CorredicaTelescopica(_)))
            .count();
        assert_eq!(corredicas, 1);
    }

    #[test]
    fn ciclar_passa_pelas_opcoes_e_o_opcional_tem_nenhum() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        // Chapa da frente (obrigatória): B18 → B06 → M18 → B18.
        e.ciclar(FRENTE, 1);
        assert_eq!(e.pedido().unwrap().material_frente, "B06");
        e.ciclar(FRENTE, 1);
        e.ciclar(FRENTE, 1);
        assert_eq!(e.pedido().unwrap().material_frente, "B18");
        e.ciclar(FRENTE, -1);
        assert_eq!(e.pedido().unwrap().material_frente, "M18");
        // Fita (opcional, uma só): F1 → nenhum → F1.
        e.ciclar(FITA_CAIXA, 1);
        assert_eq!(e.pedido().unwrap().fita_caixa, None);
        assert_eq!(e.campos()[FITA_CAIXA].valor, "(nenhum)");
        e.ciclar(FITA_CAIXA, 1);
        assert_eq!(e.pedido().unwrap().fita_caixa.as_deref(), Some("F1"));
        // Campo desconhecido não faz nada.
        e.ciclar(99, 1);
        // Chapa obrigatória com uma opção só não troca.
        assert!(e.campos()[CAIXA].pode_trocar);
    }

    #[test]
    fn nome_partida_e_recusa_sem_catalogo() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        e.definir_nome("  Balcão da pia  ");
        e.escolher_partida(2);
        let p = e.pedido().unwrap();
        assert_eq!(p.nome.as_deref(), Some("Balcão da pia"));
        assert_eq!(p.partida, PontoDePartida::Torre);
        // Índice fora da lista (são 25 pontos): a escolha não muda.
        e.escolher_partida(99);
        assert_eq!(e.partida(), PontoDePartida::Torre);

        let mut vazio = EstadoDeInsercao::default();
        vazio.abrir(&CatalogoDaEmpresa::default());
        assert!(vazio.sem_chapas());
        assert_eq!(
            vazio.aviso_sem_chapas(),
            "O catálogo da empresa está sem chapas, e o móvel sai delas. Cancele e traga a sua planilha em Móveis > Catálogo da empresa."
        );
        let erro = vazio.pedido().unwrap_err();
        assert!(erro.contains("Importe"), "{erro}");
        assert_eq!(vazio.campos()[CAIXA].valor, "(o catálogo não tem opções)");
        vazio.ciclar(CAIXA, 1);
        assert_eq!(vazio.campos()[CAIXA].valor, "(o catálogo não tem opções)");
    }

    #[test]
    fn catalogo_so_com_fitas_nao_deixa_inserir() {
        let c = CatalogoDaEmpresa {
            materiais: vec![fita("F1")],
            ..CatalogoDaEmpresa::default()
        };
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let erro = e.pedido().unwrap_err();
        assert!(erro.contains("chapa da caixa"), "{erro}");
    }

    #[test]
    fn a_ferragem_de_canto_marcada_e_a_do_tipo_do_ponto_e_o_pedido_a_exige() {
        let c = crate::movel_ui::testes::catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let pos = |p: PontoDePartida| PontoDePartida::TODOS.iter().position(|q| *q == p).unwrap();
        let valor = |e: &EstadoDeInsercao, campo: usize| e.campos()[campo].valor.clone();
        e.escolher_partida(pos(PontoDePartida::BalcaoDeCantoComCarrossel));
        assert!(valor(&e, FERRAGEM_DE_CANTO).starts_with("CARROSSEL"));
        e.escolher_partida(pos(PontoDePartida::BalcaoCegoComCantoMagico));
        assert!(valor(&e, FERRAGEM_DE_CANTO).starts_with("CANTO-MAGICO"));
        e.escolher_partida(pos(PontoDePartida::Balcao));
        assert_eq!(valor(&e, FERRAGEM_DE_CANTO), "(nenhum)");
        // Sem a ferragem marcada, o carrossel não sai: a frase manda escolher.
        e.escolher_partida(pos(PontoDePartida::BalcaoDeCantoComCarrossel));
        e.ciclar(FERRAGEM_DE_CANTO, 1);
        e.ciclar(FERRAGEM_DE_CANTO, 1);
        let erro = e.pedido().unwrap_err();
        assert!(erro.starts_with("Escolha a ferragem de canto"), "{erro}");
        // Sem a dobradiça de ligação marcada, a porta em L não sai.
        e.escolher_partida(pos(PontoDePartida::AereoDeCantoPortaEmL));
        assert!(valor(&e, LIGACAO).starts_with("LIG-45"));
        e.ciclar(LIGACAO, 1);
        let erro = e.pedido().unwrap_err();
        assert!(erro.starts_with("Escolha a dobradiça de ligação"), "{erro}");
    }

    #[test]
    fn medidas_digitadas_vazias_ficam_com_as_de_fabrica() {
        assert_eq!(EstadoDeInsercao::medidas(["", "  "]), Ok([None; 2]));
    }

    #[test]
    fn medidas_digitadas_aceitam_unidades_e_arredondam_ao_decimo() {
        let medidas = EstadoDeInsercao::medidas(["1200", "0,56m"]).unwrap();
        assert_eq!(
            medidas,
            [
                Some(Medida::de_decimos(12000)),
                Some(Medida::de_decimos(5600)),
            ]
        );
        // Só um campo preenchido: o outro fica `None`.
        assert_eq!(
            EstadoDeInsercao::medidas(["900,04", ""]).unwrap(),
            [Some(Medida::de_decimos(9000)), None]
        );
    }

    #[test]
    fn medidas_digitadas_invalidas_dizem_qual_campo_e_porque() {
        let erro = |textos: [&str; 2]| EstadoDeInsercao::medidas(textos).unwrap_err();
        // O "1.200" é ambíguo (milhar ou decimal?).
        let e = erro(["1.200", ""]);
        assert!(e.starts_with("Altura: ") && e.contains("ambígu"), "{e}");
        assert!(erro(["abc", ""]).starts_with("Altura: "));
        assert!(erro(["", "-5"]).starts_with("Profundidade: "));
        // 0,04 mm arredonda para 0: não é uma medida positiva.
        assert_eq!(erro(["0,04", ""]), "Altura: Informe uma medida positiva.");
        assert!(erro(["0", ""]).starts_with("Altura: "));
        // Grande demais para o programa: a frase não é a de "positiva".
        let e = erro(["99999999999999m", ""]);
        assert!(e.contains("fora do que o programa aceita"), "{e}");
        assert!(!e.contains("positiva"), "{e}");
    }

    #[test]
    fn rotulo_da_altura_diz_com_pes_so_nas_partidas_que_tem_pes() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        for (i, partida) in PontoDePartida::TODOS.iter().enumerate() {
            e.escolher_partida(i);
            let esperado = if matches!(
                partida,
                PontoDePartida::Aereo
                    | PontoDePartida::AereoBasculante
                    | PontoDePartida::Nicho
                    | PontoDePartida::AereoEmL
                    | PontoDePartida::AereoDeCantoPortaEmL
                    | PontoDePartida::AereoDiagonal
            ) {
                "Altura"
            } else {
                "Altura total (com pés)"
            };
            assert_eq!(e.rotulo_da_altura(), esperado, "{partida:?}");
            assert_eq!(partida.tem_pes(), esperado != "Altura", "{partida:?}");
        }
    }

    #[test]
    fn medida_fora_dos_limites_volta_com_a_frase_e_nao_insere() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let pedido = e.pedido().unwrap();
        let mut s = Sessao::nova();
        let mut largo = pedido.clone();
        largo.larguras[0] = Some(medida_positiva("3000").unwrap());
        let erro = s
            .inserir_movel_com_medidas(&largo, &catalogo(), [None, None])
            .unwrap_err();
        assert_eq!(
            erro.to_string(),
            "A largura de 3000 mm passa do tamanho da chapa (2750 × 1850 mm)."
        );
        let medidas = EstadoDeInsercao::medidas(["", "3cm"]).unwrap();
        let erro = s
            .inserir_movel_com_medidas(&pedido, &catalogo(), medidas)
            .unwrap_err();
        assert!(
            erro.to_string().contains("a medida mínima é 50 mm"),
            "{erro}"
        );
        assert!(s.projeto().moveis().is_empty());
        // A altura é a total, com os pés: 870 → caixa de 770.
        let medidas = EstadoDeInsercao::medidas(["870", ""]).unwrap();
        let (m, _) = s
            .inserir_movel_com_medidas(&pedido, &catalogo(), medidas)
            .unwrap();
        assert_eq!(s.parametros_do_movel(m).unwrap().altura.mm(), 770.0);
    }

    #[test]
    fn sem_medida_da_fita_nao_ha_largura_sugerida() {
        assert_eq!(
            referencia_da_fita(&Sessao::nova()),
            (String::new(), String::new())
        );
    }

    #[test]
    fn fechar_esconde_e_limpa_o_erro() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        e.definir_erro("não deu");
        e.fechar();
        assert!(!e.aberta && e.erro().is_empty());
    }

    #[test]
    fn o_erro_da_largura_usa_o_rotulo_do_campo_do_ponto() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let pos = |p: PontoDePartida| PontoDePartida::TODOS.iter().position(|q| *q == p).unwrap();
        // No reto o campo é "Largura", e o erro também (não "Largura A").
        e.escolher_partida(pos(PontoDePartida::Balcao));
        assert!(
            e.larguras(["0", "", ""])
                .unwrap_err()
                .starts_with("Largura: ")
        );
        e.escolher_partida(pos(PontoDePartida::BalcaoEmL));
        assert!(
            e.larguras(["0", "", ""])
                .unwrap_err()
                .starts_with("Largura A: ")
        );
        assert!(
            e.larguras(["1200", "0", ""])
                .unwrap_err()
                .starts_with("Largura B: ")
        );
        e.escolher_partida(pos(PontoDePartida::RoupeiroEmU));
        assert!(
            e.larguras(["", "", "0"])
                .unwrap_err()
                .starts_with("Largura C: ")
        );
        assert_eq!(e.rotulo_da_largura(), "Largura A");
    }

    /// O seletor de `inserir.slint` mostra a família escolhida numa grade de 3 × 4: cada ponto
    /// da família tem uma casa, e cada ponto de partida está numa família só.
    #[test]
    fn o_seletor_mostra_so_a_familia_escolhida_numa_grade_de_3_por_4() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let mut vistos = Vec::new();
        for (i, familia) in FamiliaDePartida::TODAS.iter().enumerate() {
            e.escolher_familia(i);
            assert_eq!(e.familia(), *familia);
            let pontos = e.pontos_da_familia();
            assert!(
                pontos.len() <= 12,
                "{}: {} pontos",
                familia.nome(),
                pontos.len()
            );
            for (k, p) in &pontos {
                assert_eq!(PontoDePartida::TODOS[*k], *p);
                assert_eq!(p.familia(), *familia);
                vistos.push(*p);
            }
        }
        assert_eq!(vistos.len(), PontoDePartida::TODOS.len());
    }

    /// Trocar de aba mantém o ponto atual se ele já é da família; senão vai o primeiro dela. E a
    /// escolha de um ponto leva a aba dele.
    #[test]
    fn trocar_de_familia_mantem_o_ponto_so_quando_ele_e_da_familia() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let pos = |p: PontoDePartida| PontoDePartida::TODOS.iter().position(|q| *q == p).unwrap();
        e.escolher_partida(pos(PontoDePartida::BalcaoEmL));
        assert_eq!(e.familia(), FamiliaDePartida::CozinhaEmL);
        e.escolher_familia(3); // Sala e escritório
        assert_eq!(e.familia(), FamiliaDePartida::SalaEEscritorio);
        assert_eq!(e.partida(), PontoDePartida::Nicho, "primeiro da sala");
        e.escolher_familia(4); // Banheiro
        assert_eq!(e.partida(), PontoDePartida::BancadaBanheiroEmL);
        e.escolher_familia(2); // Dormitório
        assert_eq!(e.partida(), PontoDePartida::RoupeiroDeCorrer);
        e.escolher_partida(pos(PontoDePartida::ClosetEmL));
        assert_eq!(e.familia(), FamiliaDePartida::Dormitorio);
        e.escolher_familia(2);
        assert_eq!(
            e.partida(),
            PontoDePartida::ClosetEmL,
            "o ponto atual é da família"
        );
    }

    #[test]
    fn os_trechos_de_cada_ponto_batem_com_a_receita_que_o_motor_monta() {
        let c = crate::movel_ui::testes::catalogo();
        for partida in PontoDePartida::TODOS {
            let mut s = Sessao::nova();
            let p = crate::movel_ui::testes::pedido_do_ponto(partida);
            let m = s.inserir_movel_de_partida(&p, &c).unwrap();
            let trechos = s.parametros_do_movel(m).unwrap().trechos;
            assert_eq!(trechos, partida.trechos(), "{partida:?}");
        }
    }

    /// Um projeto com os ambientes dados, na ordem da lista (`(nome, ordem, nível)`).
    fn projeto_com_ambientes(lista: &[(&str, u32, Option<&str>)]) -> Projeto {
        use modelo::Nivel;
        let mut projeto = Projeto::novo("Teste");
        projeto
            .transacao("Montar", |tx| {
                let mut niveis: Vec<(String, Id<Nivel>)> = Vec::new();
                for (nome, ordem, nivel) in lista {
                    let nivel_id = nivel.map(|n| {
                        if let Some((_, id)) = niveis.iter().find(|(x, _)| x == n) {
                            return *id;
                        }
                        let id = tx.inserir(Nivel {
                            nome: n.to_string(),
                            elevacao: f64::from(*ordem) * 2800.0,
                            pe_direito: 2800.0,
                            ordem: *ordem,
                            etiquetas: vec![],
                        });
                        niveis.push((n.to_string(), id));
                        id
                    });
                    tx.inserir(Ambiente {
                        codigo: 0,
                        nome: nome.to_string(),
                        pe_direito: 2700.0,
                        ordem: *ordem,
                        nivel: nivel_id,
                        etiquetas: vec![],
                    });
                }
                Ok(())
            })
            .expect("montar");
        projeto
    }

    #[test]
    fn ambientes_com_o_mesmo_nome_se_distinguem_pelo_nivel() {
        let projeto = projeto_com_ambientes(&[
            ("Sala", 0, Some("Térreo")),
            ("Sala", 1, Some("Piso 1")),
            ("Cozinha", 2, None),
        ]);
        let nomes: Vec<String> = opcoes_de_ambiente(&projeto)
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        assert_eq!(nomes, ["Sala · Térreo", "Sala · Piso 1", "Cozinha"]);
    }

    #[test]
    fn ambientes_iguais_no_mesmo_nivel_se_distinguem_pelo_codigo() {
        let projeto =
            projeto_com_ambientes(&[("Sala", 0, Some("Térreo")), ("Sala", 1, Some("Térreo"))]);
        let nomes: Vec<String> = opcoes_de_ambiente(&projeto)
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        assert_eq!(nomes.len(), 2);
        assert_ne!(nomes[0], nomes[1], "{nomes:?}");
        assert!(
            nomes.iter().all(|n| n.contains("Sala · Térreo (código ")),
            "{nomes:?}"
        );
    }

    #[test]
    fn o_campo_comeca_no_ambiente_inicial_e_sem_selecao_no_de_menor_ordem() {
        let projeto = projeto_com_ambientes(&[("Cozinha", 0, None), ("Quarto", 1, None)]);
        let opcoes = opcoes_de_ambiente(&projeto);
        let (cozinha, quarto) = (opcoes[0].0, opcoes[1].0);
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        e.definir_ambientes(opcoes.clone(), None);
        assert_eq!(e.campo_ambiente().valor, "Cozinha");
        assert_eq!(e.ambiente_escolhido(), Some(cozinha));
        e.definir_ambientes(opcoes, Some(quarto));
        assert_eq!(e.campo_ambiente().valor, "Quarto");
        assert_eq!(e.pedido().unwrap().ambiente, Some(quarto));
    }

    #[test]
    fn as_setas_do_ambiente_dao_a_volta_e_o_pedido_leva_o_escolhido() {
        let projeto = projeto_com_ambientes(&[("Cozinha", 0, None), ("Quarto", 1, None)]);
        let opcoes = opcoes_de_ambiente(&projeto);
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        e.definir_ambientes(opcoes.clone(), None);
        assert!(e.campo_ambiente().pode_trocar);
        e.ciclar_ambiente(1);
        assert_eq!(e.campo_ambiente().valor, "Quarto");
        assert_eq!(e.pedido().unwrap().ambiente, Some(opcoes[1].0));
        e.ciclar_ambiente(1);
        assert_eq!(e.campo_ambiente().valor, "Cozinha", "a volta");
        e.ciclar_ambiente(-1);
        assert_eq!(e.campo_ambiente().valor, "Quarto");
    }

    #[test]
    fn projeto_sem_ambiente_mostra_que_sera_criado_e_nao_troca() {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        e.definir_ambientes(opcoes_de_ambiente(&Projeto::novo("Vazio")), None);
        let campo = e.campo_ambiente();
        assert_eq!(campo.valor, "(será criado ao inserir)");
        assert!(!campo.pode_trocar);
        e.ciclar_ambiente(1);
        assert_eq!(e.pedido().unwrap().ambiente, None);
    }

    #[test]
    fn abrir_zera_a_lista_de_ambientes() {
        let projeto = projeto_com_ambientes(&[("Cozinha", 0, None), ("Quarto", 1, None)]);
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        e.definir_ambientes(opcoes_de_ambiente(&projeto), None);
        e.abrir(&catalogo());
        assert_eq!(e.ambiente_escolhido(), None);
    }

    /// A oferta de um pedido de `total` (em décimos de mm), com o padrão de porta e prateleira.
    fn oferta(total: i32, minimo: u32, maximo: u32, sem_aviso: Option<u32>) -> OfertaDeInsercao {
        OfertaDeInsercao {
            total: Medida::de_decimos(total),
            limite: "da chapa (2750 × 1850 mm)".into(),
            cada_ate: None,
            minimo,
            maximo,
            sem_aviso,
            com_porta: true,
            com_prateleira: true,
        }
    }

    /// O pedido do ponto `partida` com a largura de `largura` (em décimos de mm), do catálogo de teste.
    fn pedido_na_partida(partida: PontoDePartida, largura: i32) -> PedidoDeInsercao {
        let mut e = EstadoDeInsercao::default();
        e.abrir(&catalogo());
        let i = PontoDePartida::TODOS
            .iter()
            .position(|p| *p == partida)
            .unwrap();
        e.escolher_partida(i);
        let mut p = e.pedido().unwrap();
        p.larguras[0] = Some(Medida::de_decimos(largura));
        p
    }

    /// O diálogo com só a largura A digitada (`largura`, em mm) e confirmada.
    fn confirmar_com(
        e: &mut EstadoDeInsercao,
        s: &mut Sessao,
        c: &CatalogoDaEmpresa,
        largura: &str,
        agora: Instant,
    ) -> Option<(Id<Movel>, Vec<String>)> {
        confirmar(e, s, c, [largura, "", "", "", ""], agora)
    }

    /// Um diálogo com o balcão de 3000 mm confirmado: a pergunta aberta às `t0`.
    fn com_pergunta_de_3000(t0: Instant) -> (EstadoDeInsercao, Sessao, CatalogoDaEmpresa) {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", t0).is_none());
        assert!(e.pergunta().is_some(), "{}", e.erro());
        (e, s, c)
    }

    /// O catálogo de teste com refilo de 10 mm em todas as chapas.
    fn catalogo_com_refilo() -> CatalogoDaEmpresa {
        let mut c = catalogo();
        for m in c.materiais.iter_mut() {
            if let TipoMaterial::Chapa { refilo, .. } = &mut m.tipo {
                *refilo = Medida::de_decimos(100);
            }
        }
        c
    }

    /// O diálogo no ponto `partida`, com a largura A `largura` (mm) confirmada: a pergunta aberta.
    fn pergunta_em(
        partida: PontoDePartida,
        largura: &str,
        c: &CatalogoDaEmpresa,
    ) -> EstadoDeInsercao {
        let mut e = EstadoDeInsercao::default();
        e.abrir(c);
        let i = PontoDePartida::TODOS
            .iter()
            .position(|p| *p == partida)
            .unwrap();
        e.escolher_partida(i);
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, c, largura, Instant::now()).is_none());
        assert!(e.pergunta().is_some(), "{}", e.erro());
        e
    }

    #[test]
    fn balcao_de_3000_pela_janela_tem_as_frases_com_2_e_com_3() {
        let c = catalogo();
        let mut e = pergunta_em(PontoDePartida::Balcao, "3000", &c);
        assert_eq!(
            e.pergunta().unwrap().frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos de 1500 mm?".to_owned(),
                "Com 3 módulos de 1000 mm, portas e prateleiras ficam dentro do limite do padrão."
                    .to_owned(),
                modulos_em_texto::UNIAO_NAO_GERADA.to_owned(),
            ]
        );
        e.mais_modulos();
        assert_eq!(
            e.pergunta().unwrap().frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 3 módulos de 1000 mm?".to_owned(),
                "Nessa largura, portas e prateleiras ficam dentro do limite do padrão.".to_owned(),
                modulos_em_texto::UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn torre_de_3000_pela_janela_tem_a_frase_do_padrao_com_5() {
        let c = catalogo();
        let e = pergunta_em(PontoDePartida::Torre, "3000", &c);
        assert_eq!(
            e.pergunta().unwrap().frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos de 1500 mm?".to_owned(),
                "Com 5 módulos de 600 mm, portas e prateleiras ficam dentro do limite do padrão."
                    .to_owned(),
                modulos_em_texto::UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn balcao_de_pia_de_3000_pela_janela_tem_a_frase_so_das_portas() {
        let c = catalogo();
        let e = pergunta_em(PontoDePartida::BalcaoDePia, "3000", &c);
        assert_eq!(
            e.pergunta().unwrap().frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos de 1500 mm?".to_owned(),
                "Com 3 módulos de 1000 mm, as portas ficam dentro do limite do padrão.".to_owned(),
                modulos_em_texto::UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn nicho_de_3000_pela_janela_tem_a_lista_inteira() {
        let c = catalogo();
        let e = pergunta_em(PontoDePartida::Nicho, "3000", &c);
        assert_eq!(
            e.pergunta().unwrap().frases(),
            vec![
                "3000 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Dividir em 2 módulos de 1500 mm?".to_owned(),
                modulos_em_texto::UNIAO_NAO_GERADA.to_owned(),
            ]
        );
    }

    #[test]
    fn balcao_de_5480_com_refilo_pela_janela_abre_com_3_modulos() {
        let c = catalogo_com_refilo();
        let e = pergunta_em(PontoDePartida::Balcao, "5480", &c);
        let p = e.pergunta().unwrap();
        assert_eq!(p.contagem(), "3 módulos");
        assert_eq!(
            p.frases(),
            vec![
                "5480 mm passa da chapa (2750 × 1850 mm).".to_owned(),
                "Contando o refilo e a chapa do fundo, cada módulo vai até 2730 mm.".to_owned(),
                "Dividir em 3 módulos: 1827, 1827 e 1826 mm?".to_owned(),
                "Com 6 módulos de até 914 mm, portas e prateleiras ficam dentro do limite do padrão."
                    .to_owned(),
                modulos_em_texto::UNIAO_NAO_GERADA.to_owned(),
            ]
        );
        assert_eq!(p.indice_da_pergunta(), 2);
    }

    #[test]
    fn balcao_de_5490_e_5491_pela_janela_inserem_3_modulos() {
        let c = catalogo();
        let mut e = pergunta_em(PontoDePartida::Balcao, "5490", &c);
        if e.pergunta().unwrap().contagem() == "2 módulos" {
            e.mais_modulos();
        }
        assert_eq!(e.pergunta().unwrap().contagem(), "3 módulos");
        assert_eq!(
            e.pergunta().unwrap().inserir(),
            "Inserir 3 módulos de 1830 mm"
        );
        let mut e = pergunta_em(PontoDePartida::Balcao, "5491", &c);
        if e.pergunta().unwrap().contagem() == "2 módulos" {
            e.mais_modulos();
        }
        assert_eq!(e.pergunta().unwrap().contagem(), "3 módulos");
        assert_eq!(e.pergunta().unwrap().inserir(), "Inserir 3 módulos");
    }

    #[test]
    fn o_negrito_e_a_pergunta_do_balcao_de_3000() {
        let c = catalogo();
        let e = pergunta_em(PontoDePartida::Balcao, "3000", &c);
        let p = e.pergunta().unwrap();
        assert_eq!(
            p.frases()[p.indice_da_pergunta()],
            "Dividir em 2 módulos de 1500 mm?"
        );
    }

    /// Altura e profundidade digitadas chegam a todos os módulos, e também ao móvel único.
    #[test]
    fn altura_e_profundidade_chegam_aos_modulos_e_ao_movel_unico() {
        let c = catalogo();
        let t0 = Instant::now();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        let medidas = ["3000", "800", "500", "", ""];
        assert!(confirmar(&mut e, &mut s, &c, medidas, t0).is_none());
        let (primeiro, _) = inserir_modulos(&mut e, &mut s, &c, t0 + Duration::from_millis(500))
            .expect("insere os módulos");
        let ids: Vec<Id<Movel>> = s.projeto().moveis().iter().map(|(id, _)| id).collect();
        assert_eq!(ids.len(), 2);
        for id in ids {
            let p = s.parametros_do_movel(id).unwrap();
            assert_eq!(p.altura_total.mm(), 800.0);
            assert_eq!(p.profundidade.mm(), 500.0);
        }
        assert!(s.parametros_do_movel(primeiro).is_some());

        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        let medidas = ["2000", "800", "500", "", ""];
        let (unico, _) = confirmar(&mut e, &mut s, &c, medidas, t0).expect("insere o móvel só");
        let p = s.parametros_do_movel(unico).unwrap();
        assert_eq!(p.altura_total.mm(), 800.0);
        assert_eq!(p.profundidade.mm(), 500.0);
    }

    /// Em 3001 mm, em dois módulos: o primeiro (1501 mm) é o que fica devolvido e selecionado.
    #[test]
    fn o_devolvido_e_o_primeiro_modulo() {
        let c = catalogo();
        let t0 = Instant::now();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, &c, "3001", t0).is_none());
        assert_eq!(e.pergunta().unwrap().contagem(), "2 módulos");
        let (devolvido, _) =
            inserir_modulos(&mut e, &mut s, &c, t0 + Duration::from_millis(500)).expect("insere");
        assert_eq!(s.movel_unico_selecionado(), Some(devolvido));
        assert_eq!(
            s.parametros_do_movel(devolvido).unwrap().largura.mm(),
            1501.0
        );
    }

    /// Depois da recusa de 24500, o erro some quando o 3000 abre a pergunta.
    #[test]
    fn o_erro_antigo_some_ao_confirmar_de_novo() {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, &c, "24500", Instant::now()).is_none());
        assert!(!e.erro().is_empty());
        assert!(
            s.mensagem()
                .starts_with("Não foi possível inserir o móvel: "),
            "{}",
            s.mensagem()
        );
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", Instant::now()).is_none());
        assert!(e.pergunta().is_some(), "{}", e.erro());
        assert_eq!(e.erro(), "");
    }

    #[test]
    fn menos_e_mais_param_nas_pontas() {
        let agora = Instant::now();
        let mut p = PerguntaDeInsercao::nova(
            oferta(30000, 2, 8, None),
            pedido_na_partida(PontoDePartida::Balcao, 30000),
            [None; 2],
            agora,
        );
        assert!(!p.pode_menos() && p.pode_mais());
        p.menos();
        assert_eq!(p.modulos, 2, "no mínimo, o − não muda nada");
        for _ in 0..10 {
            p.mais();
        }
        assert_eq!(p.modulos, 8);
        assert!(!p.pode_mais() && p.pode_menos());
    }

    #[test]
    fn confirmar_com_3000_abre_a_pergunta_e_nao_insere() {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        let r = confirmar_com(&mut e, &mut s, &c, "3000", Instant::now());
        assert!(r.is_none());
        assert!(e.pergunta().is_some(), "{}", e.erro());
        assert_eq!(e.erro(), "");
        assert!(s.projeto().moveis().is_empty());
    }

    #[test]
    fn confirmar_com_2000_insere_como_hoje() {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        let r = confirmar_com(&mut e, &mut s, &c, "2000", Instant::now());
        assert!(r.is_some());
        assert!(e.pergunta().is_none() && !e.aberta);
        assert_eq!(s.projeto().moveis().len(), 1);
    }

    #[test]
    fn confirmar_com_24500_e_com_altura_2900_da_erro_e_nao_abre_a_pergunta() {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, &c, "24500", Instant::now()).is_none());
        assert!(e.pergunta().is_none());
        assert!(
            e.erro().starts_with("Não foi possível inserir: "),
            "{}",
            e.erro()
        );
        let r = confirmar(
            &mut e,
            &mut s,
            &c,
            ["3000", "2900", "", "", ""],
            Instant::now(),
        );
        assert!(r.is_none() && e.pergunta().is_none());
        assert!(
            e.erro().starts_with("Não foi possível inserir: "),
            "{}",
            e.erro()
        );
        assert!(s.projeto().moveis().is_empty());
    }

    #[test]
    fn inserir_modulos_a_499_ms_nao_faz_nada_e_a_500_insere() {
        let c = catalogo();
        let t0 = Instant::now();
        let (mut e, mut s, _) = com_pergunta_de_3000(t0);
        assert!(inserir_modulos(&mut e, &mut s, &c, t0 + Duration::from_millis(499)).is_none());
        assert!(e.pergunta().is_some(), "a 499 ms a pergunta segue aberta");
        assert!(s.projeto().moveis().is_empty());
        let (primeiro, _) = inserir_modulos(&mut e, &mut s, &c, t0 + Duration::from_millis(500))
            .expect("a 500 ms insere");
        assert_eq!(s.projeto().moveis().len(), 2);
        assert!(!e.aberta && e.pergunta().is_none());
        assert!(s.projeto().obter(primeiro).is_some());
    }

    #[test]
    fn inserir_modulos_insere_o_numero_escolhido_e_nao_o_minimo() {
        let c = catalogo();
        let t0 = Instant::now();
        let (mut e, mut s, _) = com_pergunta_de_3000(t0);
        e.mais_modulos();
        assert_eq!(e.pergunta().map(|p| p.modulos), Some(3));
        inserir_modulos(&mut e, &mut s, &c, t0 + Duration::from_millis(500))
            .expect("insere os três");
        assert_eq!(
            s.projeto().moveis().len(),
            3,
            "o escolhido, e não o mínimo de 2"
        );
    }

    #[test]
    fn voltar_abrir_e_fechar_tiram_a_pergunta() {
        let c = catalogo();
        let t0 = Instant::now();
        let (mut e, _, _) = com_pergunta_de_3000(t0);
        let campos = e.campos();
        e.voltar_dos_modulos();
        assert!(e.pergunta().is_none());
        assert_eq!(e.campos(), campos, "Voltar devolve os campos como estavam");
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", t0).is_none());
        e.abrir(&c);
        assert!(e.pergunta().is_none());
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", t0).is_none());
        e.fechar();
        assert!(e.pergunta().is_none());
    }

    #[test]
    fn com_a_pergunta_aberta_os_campos_nao_mudam_e_se_insere_o_pedido_guardado() {
        let c = catalogo();
        let t0 = Instant::now();
        let projeto = projeto_com_ambientes(&[("Cozinha", 0, None), ("Quarto", 1, None)]);
        let opcoes = opcoes_de_ambiente(&projeto);
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        e.definir_ambientes(opcoes, None);
        // A sessão tem o projeto dos ambientes, para o pedido com o ambiente escolhido inserir.
        let mut s = Sessao::com_projeto(projeto);
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", t0).is_none());
        assert!(e.pergunta().is_some(), "{}", e.erro());
        let campos = e.campos();
        let familia = e.familia();
        let ambiente = e.ambiente_escolhido();
        e.ciclar(FRENTE, 1);
        e.definir_nome("Outro");
        e.escolher_partida(3);
        e.escolher_familia(3);
        e.ciclar_ambiente(1);
        assert_eq!(e.campos(), campos);
        assert_eq!(e.partida(), PontoDePartida::Balcao);
        assert_eq!(e.familia(), familia);
        assert_eq!(e.ambiente_escolhido(), ambiente);
        assert_eq!(e.campo_ambiente().valor, "Cozinha");
        e.voltar_dos_modulos();
        assert_ne!(e.pedido().unwrap().nome.as_deref(), Some("Outro"));
        assert_eq!(e.familia(), familia);
        assert_eq!(e.ambiente_escolhido(), ambiente);
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", t0).is_none());
        let (primeiro, _) =
            inserir_modulos(&mut e, &mut s, &c, t0 + Duration::from_millis(500)).expect("insere");
        let nome = s.parametros_do_movel(primeiro).unwrap().nome;
        assert_ne!(nome, "Outro");
    }

    #[test]
    fn falha_ao_inserir_os_modulos_tira_a_pergunta_e_mostra_o_erro() {
        let t0 = Instant::now();
        let (mut e, mut s, _) = com_pergunta_de_3000(t0);
        let antes = s.projeto().clone();
        // Sem a chapa na hora de inserir: o pedido não se divide mais.
        let sem_chapa = CatalogoDaEmpresa {
            materiais: vec![fita("F1")],
            ..CatalogoDaEmpresa::default()
        };
        let r = inserir_modulos(&mut e, &mut s, &sem_chapa, t0 + Duration::from_millis(500));
        assert!(r.is_none());
        assert!(e.pergunta().is_none());
        assert!(
            e.erro().starts_with("Não foi possível inserir: "),
            "{}",
            e.erro()
        );
        assert_eq!(*s.projeto(), antes);
    }

    #[test]
    fn gaveteiro_de_3000_continua_com_a_recusa_de_hoje() {
        let c = catalogo();
        let mut e = EstadoDeInsercao::default();
        e.abrir(&c);
        let i = PontoDePartida::TODOS
            .iter()
            .position(|p| *p == PontoDePartida::Gaveteiro)
            .unwrap();
        e.escolher_partida(i);
        let mut s = Sessao::nova();
        assert!(confirmar_com(&mut e, &mut s, &c, "3000", Instant::now()).is_none());
        assert!(e.pergunta().is_none());
        assert!(
            e.erro().contains("passa do tamanho da chapa"),
            "{}",
            e.erro()
        );
    }
}
