//! A fusão de vários documentos num só: o espaço do modelo do DXF composto da prancha.
//!
//! Cada fonte (uma vista gerada, o desenho livre dela, o desenho da prancha, a moldura) é um
//! [`Documento2D`] com as tabelas e os blocos dela. [`Fusao::incorporar`] leva as entidades de uma
//! fonte para o composto, deslocadas para a vaga dela, e funde as tabelas **sem perder nada calado**:
//!
//! - camada, tipo de linha, estilo de texto e estilo de cota de mesmo nome e mesma definição viram
//!   um só; de definição diferente, **vale o primeiro** e o aviso diz qual;
//! - o estilo de cota `AX-COTA` (que cada vista tem na escala dela) é renomeado por escala,
//!   `AX-COTA-1-50`, e as cotas e chamadas apontam para o certo;
//! - bloco anônimo (`*U`, `*X`...) recebe nome novo; bloco com nome repetido e conteúdo diferente
//!   também (`NOME_2`); com o mesmo conteúdo, é um só;
//! - o desenho da cota (bloco `*D`) é **copiado para cada cota**, deslocado junto com ela;
//! - o `Id` de entidade repetido (duas vistas do mesmo tipo geram os mesmos `Id` para o mesmo
//!   objeto) ganha um novo, e as referências por `Id` (ligação da cota, contorno da janela,
//!   anotação da chamada) o acompanham: o gravador usa o `Id` como identidade do handle.
//!
//! Só entram os blocos alcançados pelas entidades que entram (e pelos estilos de cota).

use std::collections::{HashMap, HashSet};

use modelo::{
    Bloco, Camada, Documento2D, Entidade2D, EstiloCota, EstiloTexto, Forma2D, GrupoDxf, Id,
    TipoLinha, Uuid, VariavelCota, Vetor3D, mesmo_nome,
};

use crate::comandos::transformacao::{Similaridade, transformar_forma};
use crate::dxf::numero_dxf;

/// O que muda de uma fonte para o composto.
#[derive(Clone, Copy, Debug)]
pub(super) struct Contexto<'a> {
    /// Como a fonte se chama nos avisos («vista Planta baixa»).
    pub rotulo: &'a str,
    /// O deslocamento (da vaga) aplicado a cada ponto.
    pub deslocamento: (f64, f64),
    /// O fator multiplicado na escala de tipo de linha de cada entidade (o composto usa
    /// `$LTSCALE` 1 e a fonte tinha o dela; ver o módulo pai). 1: nada muda.
    pub fator_do_tipo: f64,
    /// O denominador da vista de que a fonte vem (dá o nome `AX-COTA-1-n`); `None`: o do próprio
    /// estilo (a variável `DIMSCALE`).
    pub denominador: Option<u32>,
}

pub(super) struct Fusao {
    pub doc: Documento2D,
    /// Os avisos da fusão, sem repetição, na ordem em que apareceram.
    pub avisos: Vec<String>,
    avisados: HashSet<String>,
    ids: HashSet<Id<Entidade2D>>,
    contador: u128,
    nomes: HashSet<String>,
    anonimos: u32,
    /// Posição em `doc.blocos` de cada bloco do composto, pelo nome em minúsculas: a busca por
    /// nome (`Documento2D::bloco`) é linear e a fusão a faz a cada cota (milhares por vista).
    indice_dos_blocos: HashMap<String, usize>,
}

/// Os nomes novos de uma fonte: bloco e estilo de cota. Leva também a posição de cada bloco da
/// fonte pelo nome (em minúsculas; o primeiro de cada nome vale, como em `Documento2D::bloco`),
/// porque a busca linear por nome, feita a cada cota, tornava a fusão quadrática.
#[derive(Default)]
struct Mapa {
    blocos: HashMap<String, String>,
    estilos_de_cota: HashMap<String, String>,
    posicao_na_fonte: HashMap<String, usize>,
}

impl Mapa {
    fn da_fonte(d: &Documento2D) -> Self {
        let mut posicao_na_fonte = HashMap::with_capacity(d.blocos.len());
        for (i, b) in d.blocos.iter().enumerate() {
            posicao_na_fonte.entry(b.nome.to_lowercase()).or_insert(i);
        }
        Mapa {
            posicao_na_fonte,
            ..Mapa::default()
        }
    }
    /// A posição do bloco `nome` em `d.blocos` (a fonte de que o mapa saiu).
    fn posicao(&self, nome: &str) -> Option<usize> {
        self.posicao_na_fonte.get(&nome.to_lowercase()).copied()
    }
    fn bloco(&self, nome: &str) -> Option<&String> {
        self.blocos.get(&nome.to_lowercase())
    }
    fn estilo(&self, nome: &str) -> Option<&String> {
        self.estilos_de_cota.get(&nome.to_lowercase())
    }
}

/// Os nomes dos blocos de seta (341 a 344) de uma lista de ajustes de cota.
fn setas_do_ajuste(ajustes: &[VariavelCota]) -> impl Iterator<Item = String> + '_ {
    ajustes
        .iter()
        .filter(|v| (341..=344).contains(&v.codigo) && !v.valor.is_empty())
        .map(|v| v.valor.clone())
}

/// Troca os blocos de seta (341 a 344) pelos nomes novos.
fn trocar_setas(ajustes: &mut [VariavelCota], mapa: &Mapa) {
    for v in ajustes.iter_mut() {
        if (341..=344).contains(&v.codigo)
            && let Some(n) = mapa.bloco(&v.valor)
        {
            v.valor = n.clone();
        }
    }
}

impl Fusao {
    pub(super) fn nova() -> Self {
        let mut doc = Documento2D::novo();
        doc.unidade = 4;
        // As vistas e a prancha trazem os tipos de linha em mm de papel; o composto os deixa em mm
        // de papel (`$LTSCALE` 1 e `$PSLTSCALE` 1: o padrão do AutoCAD escala o tracejado pela janela).
        doc.escala_tipos_linha = 1.0;
        let nomes = HashSet::new();
        Fusao {
            doc,
            avisos: Vec::new(),
            avisados: HashSet::new(),
            ids: HashSet::new(),
            contador: 0,
            nomes,
            anonimos: 0,
            indice_dos_blocos: HashMap::new(),
        }
    }

    /// O bloco do composto com este nome (sem diferença de caixa).
    fn bloco_do_composto(&self, nome: &str) -> Option<&Bloco> {
        let i = *self.indice_dos_blocos.get(&nome.to_lowercase())?;
        self.doc.blocos.get(i)
    }

    /// Acrescenta o bloco ao composto (e ao índice). O primeiro de cada nome vale, como na busca.
    fn acrescentar_bloco(&mut self, bloco: Bloco) {
        self.indice_dos_blocos
            .entry(bloco.nome.to_lowercase())
            .or_insert(self.doc.blocos.len());
        self.doc.blocos.push(bloco);
    }

    pub(super) fn avisar(&mut self, texto: impl Into<String>) {
        let texto = texto.into();
        if self.avisados.insert(texto.clone()) {
            self.avisos.push(texto);
        }
    }

    /// Um `Id` novo, determinístico.
    pub(super) fn id_novo(&mut self) -> Id<Entidade2D> {
        loop {
            self.contador += 1;
            let id = Id::de_uuid(Uuid::from_u128(
                0xA713_0000_0000_0000_0000_0000_0000_0000 + self.contador,
            ));
            if self.ids.insert(id) {
                return id;
            }
        }
    }

    /// Registra os `Id` das entidades que o composto passa a ter e troca os que repetem.
    pub(super) fn registrar_ids(&mut self, lista: &mut [Entidade2D]) {
        let mut trocas: HashMap<Id<Entidade2D>, Id<Entidade2D>> = HashMap::new();
        for e in lista.iter_mut() {
            if !self.ids.insert(e.id) {
                let antigo = e.id;
                let novo = self.id_novo();
                e.id = novo;
                trocas.insert(antigo, novo);
            }
        }
        if trocas.is_empty() {
            return;
        }
        for e in lista.iter_mut() {
            match &mut e.forma {
                Forma2D::Cota(c) => {
                    for l in &mut c.ligacoes {
                        if let Some(x) = l.entidade.and_then(|id| trocas.get(&id)) {
                            l.entidade = Some(*x);
                        }
                    }
                }
                Forma2D::Chamada(c) => {
                    if let Some(x) = c.anotacao.and_then(|id| trocas.get(&id)) {
                        c.anotacao = Some(*x);
                    }
                }
                Forma2D::Janela(j) => {
                    if let Some(x) = j.contorno.and_then(|id| trocas.get(&id)) {
                        j.contorno = Some(*x);
                    }
                }
                _ => {}
            }
        }
    }

    // -----------------------------------------------------------------------------------
    // Tabelas
    // -----------------------------------------------------------------------------------

    fn fundir_camadas(&mut self, d: &Documento2D, rotulo: &str) {
        for c in &d.camadas {
            match self.doc.camadas.iter().find(|x| mesmo_nome(&x.nome, &c.nome)) {
                None => self.doc.camadas.push(c.clone()),
                Some(x) if mesma_camada(x, c) => {}
                Some(_) => self.avisar(format!(
                    "Camada «{}» definida de dois jeitos (a de {rotulo} difere da primeira): vale a \
                     primeira.",
                    c.nome
                )),
            }
        }
    }

    fn fundir_tipos_de_linha(&mut self, d: &Documento2D, rotulo: &str) {
        for t in &d.tipos_linha {
            match self
                .doc
                .tipos_linha
                .iter()
                .find(|x| mesmo_nome(&x.nome, &t.nome))
            {
                None => self.doc.tipos_linha.push(t.clone()),
                Some(x) if mesmo_tipo(x, t) => {}
                Some(_) => self.avisar(format!(
                    "Tipo de linha «{}» definido de dois jeitos (o de {rotulo} difere do primeiro): \
                     vale o primeiro.",
                    t.nome
                )),
            }
        }
    }

    fn fundir_estilos_de_texto(&mut self, d: &Documento2D, rotulo: &str) {
        for t in &d.estilos_texto {
            match self
                .doc
                .estilos_texto
                .iter()
                .find(|x| mesmo_nome(&x.nome, &t.nome))
            {
                None => self.doc.estilos_texto.push(t.clone()),
                Some(x) if mesmo_estilo_de_texto(x, t) => {}
                Some(_) => self.avisar(format!(
                    "Estilo de texto «{}» definido de dois jeitos (o de {rotulo} difere do primeiro): \
                     vale o primeiro.",
                    t.nome
                )),
            }
        }
    }

    fn fundir_estilos_de_cota(&mut self, d: &Documento2D, ctx: &Contexto<'_>, mapa: &mut Mapa) {
        for e in &d.estilos_cota {
            let mut novo = e.clone();
            if mesmo_nome(&e.nome, "AX-COTA") {
                let n = ctx
                    .denominador
                    .map_or_else(|| e.numero(40, 1.0).round().max(1.0) as u64, u64::from);
                novo.nome = format!("AX-COTA-1-{n}");
                mapa.estilos_de_cota
                    .insert(e.nome.to_lowercase(), novo.nome.clone());
            }
            match self
                .doc
                .estilos_cota
                .iter()
                .find(|x| mesmo_nome(&x.nome, &novo.nome))
            {
                None => self.doc.estilos_cota.push(novo),
                Some(x) if mesmo_estilo_de_cota(x, &novo) => {}
                Some(_) => self.avisar(format!(
                    "Estilo de cota «{}» definido de dois jeitos (o de {} difere do primeiro): vale \
                     o primeiro.",
                    novo.nome, ctx.rotulo
                )),
            }
        }
    }

    // -----------------------------------------------------------------------------------
    // Blocos
    // -----------------------------------------------------------------------------------

    fn nome_livre(&self, base: &str) -> String {
        let mut k = 2;
        loop {
            let candidato = format!("{base}_{k}");
            if !self.nome_usado(&candidato) {
                return candidato;
            }
            k += 1;
        }
    }

    fn nome_usado(&self, nome: &str) -> bool {
        self.nomes.contains(&nome.to_lowercase())
            || self.indice_dos_blocos.contains_key(&nome.to_lowercase())
    }

    /// Um nome anônimo novo com o prefixo do original (`*U12` -> `*U<n>`).
    fn anonimo_novo(&mut self, original: &str) -> String {
        let prefixo: String = original
            .chars()
            .take_while(|c| !c.is_ascii_digit())
            .collect();
        let prefixo = if prefixo.len() < 2 {
            "*U".to_owned()
        } else {
            prefixo
        };
        loop {
            self.anonimos += 1;
            let nome = format!("{prefixo}{}", self.anonimos);
            if !self.nome_usado(&nome) {
                self.nomes.insert(nome.to_lowercase());
                return nome;
            }
        }
    }

    /// Que blocos de `d` as entidades alcançam: por inserção, por cota e pelas setas dos estilos.
    fn alcance(d: &Documento2D, mapa: &Mapa, lista: &[Entidade2D]) -> Vec<bool> {
        let mut vivo = vec![false; d.blocos.len()];
        let mut pilha: Vec<String> = Vec::new();
        let citar = |forma: &Forma2D, pilha: &mut Vec<String>| match forma {
            Forma2D::Insercao(i) => pilha.push(i.nome_bloco.clone()),
            Forma2D::Cota(c) => {
                pilha.push(c.nome_bloco.clone());
                for v in &c.ajustes {
                    if (341..=344).contains(&v.codigo) {
                        pilha.push(v.valor.clone());
                    }
                }
            }
            _ => {}
        };
        for e in lista {
            citar(&e.forma, &mut pilha);
        }
        for estilo in &d.estilos_cota {
            for v in &estilo.variaveis {
                if (341..=344).contains(&v.codigo) {
                    pilha.push(v.valor.clone());
                }
            }
        }
        while let Some(nome) = pilha.pop() {
            let Some(i) = mapa.posicao(&nome) else {
                continue;
            };
            if vivo[i] {
                continue;
            }
            vivo[i] = true;
            for e in &d.blocos[i].entidades {
                citar(&e.forma, &mut pilha);
            }
        }
        vivo
    }

    /// Decide o nome de cada bloco alcançado (dependências primeiro) e o acrescenta ao composto.
    fn fundir_blocos(
        &mut self,
        d: &Documento2D,
        vivo: &[bool],
        cotas: &HashSet<String>,
        ctx: &Contexto<'_>,
        mapa: &mut Mapa,
    ) {
        let mut estado = vec![0u8; d.blocos.len()];
        for i in 0..d.blocos.len() {
            if vivo[i] {
                self.mapear_bloco(d, i, vivo, cotas, ctx, mapa, &mut estado);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mapear_bloco(
        &mut self,
        d: &Documento2D,
        i: usize,
        vivo: &[bool],
        cotas: &HashSet<String>,
        ctx: &Contexto<'_>,
        mapa: &mut Mapa,
        estado: &mut Vec<u8>,
    ) {
        if estado[i] != 0 {
            return;
        }
        estado[i] = 1;
        let original = &d.blocos[i];
        // O desenho da cota é copiado por cota (ver `incorporar`).
        if cotas.contains(&original.nome.to_lowercase()) {
            return;
        }
        // As inserções, o `*D` das cotas que estão no bloco e as setas delas: o nome novo de cada
        // um tem de existir antes de o bloco ser copiado (ver `preparar_entidades`).
        let mut nomes: Vec<String> = Vec::new();
        for e in &original.entidades {
            match &e.forma {
                Forma2D::Insercao(x) => nomes.push(x.nome_bloco.clone()),
                Forma2D::Cota(c) => {
                    nomes.push(c.nome_bloco.clone());
                    nomes.extend(setas_do_ajuste(&c.ajustes));
                }
                _ => {}
            }
        }
        let dependencias: Vec<usize> = nomes.iter().filter_map(|nome| mapa.posicao(nome)).collect();
        for j in dependencias {
            if vivo[j] {
                self.mapear_bloco(d, j, vivo, cotas, ctx, mapa, estado);
            }
        }
        let mut copia = original.clone();
        self.preparar_entidades(&mut copia.entidades, mapa, ctx, false, true);
        let anonimo = original.nome.starts_with('*');
        let nome = if anonimo {
            self.anonimo_novo(&original.nome)
        } else {
            match self.bloco_do_composto(&original.nome) {
                None => original.nome.clone(),
                Some(existente) if mesmo_conteudo(existente, &copia) => original.nome.clone(),
                Some(_) => {
                    let novo = self.nome_livre(&original.nome);
                    self.avisar(format!(
                        "Bloco «{}» de {} tem o mesmo nome e conteúdo diferente de outro: gravado \
                         como «{novo}».",
                        original.nome, ctx.rotulo
                    ));
                    novo
                }
            }
        };
        mapa.blocos
            .insert(original.nome.to_lowercase(), nome.clone());
        if self.bloco_do_composto(&nome).is_none() {
            self.nomes.insert(nome.to_lowercase());
            copia.nome = nome;
            self.registrar_ids(&mut copia.entidades);
            self.acrescentar_bloco(copia);
        }
    }

    // -----------------------------------------------------------------------------------
    // Entidades
    // -----------------------------------------------------------------------------------

    /// Troca nomes (bloco e estilo de cota) e o fator do tipo de linha numa lista; o deslocamento
    /// só vale para o `modelo` (`deslocar`): o conteúdo de um bloco fica nas coordenadas dele.
    ///
    /// `em_bloco`: a lista é o conteúdo de um bloco. A cota que está ali ainda aponta para o `*D`
    /// do documento de origem e passa a apontar para o nome novo dele. Na lista do espaço (modelo
    /// ou papel) isso não vale: o `*D` de cada cota já é o nome novo (ver `incorporar`).
    fn preparar_entidades(
        &mut self,
        lista: &mut [Entidade2D],
        mapa: &Mapa,
        ctx: &Contexto<'_>,
        deslocar: bool,
        em_bloco: bool,
    ) {
        let (dx, dy) = ctx.deslocamento;
        for e in lista.iter_mut() {
            if deslocar && (dx != 0.0 || dy != 0.0) {
                transladar(e, dx, dy);
            }
            if ctx.fator_do_tipo != 1.0 {
                e.comuns.escala_tipo = escala_de_tipo(e.comuns.escala_tipo, ctx.fator_do_tipo);
            }
            match &mut e.forma {
                Forma2D::Insercao(i) => {
                    if let Some(n) = mapa.bloco(&i.nome_bloco) {
                        i.nome_bloco = n.clone();
                    }
                }
                Forma2D::Cota(c) => {
                    if let Some(n) = mapa.estilo(&c.estilo) {
                        c.estilo = n.clone();
                    }
                    if em_bloco && let Some(n) = mapa.bloco(&c.nome_bloco) {
                        c.nome_bloco = n.clone();
                    }
                    trocar_setas(&mut c.ajustes, mapa);
                }
                Forma2D::Chamada(c) => {
                    if let Some(n) = mapa.estilo(&c.estilo) {
                        c.estilo = n.clone();
                    }
                }
                _ => {}
            }
        }
    }

    /// Leva as entidades de `lista` (do espaço do modelo ou do papel da fonte `d`) para o composto:
    /// funde as tabelas de `d`, os blocos alcançados e devolve as entidades prontas (deslocadas,
    /// com os nomes novos e `Id` sem repetição), para o chamador pô-las onde quiser.
    pub(super) fn incorporar(
        &mut self,
        d: &Documento2D,
        mut lista: Vec<Entidade2D>,
        ctx: &Contexto<'_>,
    ) -> Vec<Entidade2D> {
        let mut mapa = Mapa::da_fonte(d);
        self.fundir_camadas(d, ctx.rotulo);
        self.fundir_tipos_de_linha(d, ctx.rotulo);
        self.fundir_estilos_de_texto(d, ctx.rotulo);
        let estilos_antes = self.doc.estilos_cota.len();
        self.fundir_estilos_de_cota(d, ctx, &mut mapa);

        let vivo = Self::alcance(d, &mapa, &lista);
        // Os blocos de cota: o desenho de cada cota é dela.
        let cotas: HashSet<String> = lista
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Cota(c) if !c.nome_bloco.is_empty() => Some(c.nome_bloco.to_lowercase()),
                _ => None,
            })
            .collect();
        self.fundir_blocos(d, &vivo, &cotas, ctx, &mut mapa);
        // As setas (341 a 344) dos estilos que entraram agora, com o nome novo do bloco delas.
        for e in &mut self.doc.estilos_cota[estilos_antes..] {
            trocar_setas(&mut e.variaveis, &mapa);
        }
        // O desenho de cada cota, num bloco `*D` só dela, deslocado junto.
        for e in lista.iter_mut() {
            let Forma2D::Cota(c) = &mut e.forma else {
                continue;
            };
            let Some(origem) = mapa.posicao(&c.nome_bloco).map(|i| &d.blocos[i]) else {
                continue;
            };
            let mut copia = origem.clone();
            let mut entidades = std::mem::take(&mut copia.entidades);
            self.preparar_entidades(&mut entidades, &mapa, ctx, true, false);
            self.registrar_ids(&mut entidades);
            copia.entidades = entidades;
            copia.nome = self.anonimo_novo("*D");
            copia.anonimo = true;
            c.nome_bloco = copia.nome.clone();
            self.acrescentar_bloco(copia);
        }
        self.preparar_entidades(&mut lista, &mapa, ctx, true, false);
        // A cota deslocada continua com o desenho que já tinha: só os pontos andaram.
        self.registrar_ids(&mut lista);
        lista
    }
}

// ---------------------------------------------------------------------------------------
// Comparações
// ---------------------------------------------------------------------------------------

pub(crate) fn mesma_camada(a: &Camada, b: &Camada) -> bool {
    a.cor == b.cor
        && a.cor_rgb == b.cor_rgb
        && mesmo_nome(&a.tipo_linha, &b.tipo_linha)
        && a.espessura == b.espessura
        && a.ligada == b.ligada
        && a.congelada == b.congelada
        && a.travada == b.travada
        && a.imprime == b.imprime
}

pub(crate) fn mesmo_tipo(a: &TipoLinha, b: &TipoLinha) -> bool {
    a.elementos.len() == b.elementos.len()
        && a.elementos
            .iter()
            .zip(&b.elementos)
            .all(|(x, y)| (x - y).abs() < 1e-9)
}

pub(crate) fn mesmo_estilo_de_texto(a: &EstiloTexto, b: &EstiloTexto) -> bool {
    mesmo_nome(&a.fonte, &b.fonte)
        && mesmo_nome(&a.fonte_grande, &b.fonte_grande)
        && (a.altura - b.altura).abs() < 1e-9
        && (a.fator_largura - b.fator_largura).abs() < 1e-9
        && (a.inclinacao - b.inclinacao).abs() < 1e-9
        && a.geracao == b.geracao
}

fn mesmo_estilo_de_cota(a: &EstiloCota, b: &EstiloCota) -> bool {
    let ordenadas = |e: &EstiloCota| {
        let mut v: Vec<(i32, String)> = e
            .variaveis
            .iter()
            .map(|x| (x.codigo, x.valor.trim().to_owned()))
            .collect();
        v.sort();
        v
    };
    mesmo_nome(&a.estilo_texto, &b.estilo_texto) && ordenadas(a) == ordenadas(b)
}

/// Os dois blocos têm o mesmo conteúdo (sem olhar o nome nem os `Id` das entidades)?
pub(crate) fn mesmo_conteudo(a: &Bloco, b: &Bloco) -> bool {
    a.ponto_base == b.ponto_base
        && a.anonimo == b.anonimo
        && a.entidades.len() == b.entidades.len()
        && a.entidades
            .iter()
            .zip(&b.entidades)
            .all(|(x, y)| x.comuns == y.comuns && x.forma == y.forma)
}

/// A escala de tipo de linha depois de multiplicada por `fator` (a da entidade que não vale conta 1).
fn escala_de_tipo(atual: f64, fator: f64) -> f64 {
    let base = if atual > 0.0 && atual.is_finite() {
        atual
    } else {
        1.0
    };
    base * fator
}

// ---------------------------------------------------------------------------------------
// Deslocar
// ---------------------------------------------------------------------------------------

/// Desloca a entidade `(dx, dy)`. Os desenhos de cota e as ligações a objetos acompanham; a cota
/// **não** vira "desatualizada" (o desenho dela é deslocado junto, igual ao que a exibição mostra).
pub(super) fn transladar(e: &mut Entidade2D, dx: f64, dy: f64) {
    let s = Similaridade::translacao(dx, dy);
    match &mut e.forma {
        Forma2D::Guardada { tipo, grupos } => transladar_guardada(tipo, grupos, dx, dy),
        Forma2D::Cota(c) => {
            let desatualizada = c.desatualizada;
            let mut forma = Forma2D::Cota(c.clone());
            if let Some(Forma2D::Cota(mut nova)) = transformar_forma(&forma, &s) {
                nova.desatualizada = desatualizada;
                for l in &mut nova.ligacoes {
                    l.ponto = Vetor3D::novo(l.ponto.x + dx, l.ponto.y + dy, l.ponto.z);
                }
                forma = Forma2D::Cota(nova);
            }
            e.forma = forma;
        }
        forma => {
            if let Some(nova) = transformar_forma(forma, &s) {
                *forma = nova;
            }
        }
    }
}

/// Os grupos de coordenada de cada tipo guardado que são **pontos** (não vetores): somam o
/// deslocamento. `(x, y)` dos pares de código.
fn pontos_da_guardada(tipo: &str) -> &'static [(i32, i32)] {
    match tipo {
        // Centro (o eixo maior da elipse é relativo ao centro: não muda).
        "ELLIPSE" | "RAY" | "XLINE" => &[(10, 20)],
        // Pontos de controle e de ajuste (as tangentes 12 e 13 são vetores).
        "SPLINE" => &[(10, 20), (11, 21)],
        "3DFACE" | "TRACE" => &[(10, 20), (11, 21), (12, 22), (13, 23)],
        _ => &[],
    }
}

fn transladar_guardada(tipo: &str, grupos: &mut [GrupoDxf], dx: f64, dy: f64) {
    for g in grupos.iter_mut() {
        for &(cx, cy) in pontos_da_guardada(tipo) {
            let delta = if g.codigo == cx {
                dx
            } else if g.codigo == cy {
                dy
            } else {
                continue;
            };
            if let Ok(v) = g.valor.trim().parse::<f64>()
                && let Ok(texto) = numero_dxf(v + delta)
            {
                g.valor = texto;
            }
            break;
        }
    }
}
