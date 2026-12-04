# Importar OBJ, Collada, 3DS e .gltf com pasta: plano de programação

**Objetivo:** `crates/importador` lê OBJ, Collada (.dae), 3DS e .gltf com pasta, além do .glb, devolvendo sempre a mesma `Cena` com a medição de chapa por nó e por corpo solto.

**Desenho aprovado pelo Felipe (cards, 2026-12-04):** https://claude.ai/artifact/FmN2okCSLUSEb2BM7Ro2qM. Decisões dele: XML do Collada com `roxmltree`; móvel que vem como um objeto só é separado em corpos soltos e cada corpo é medido; leitores próprios para os outros formatos.

## Regras gerais (valem para todas as tarefas)

- Rust 1.97, edição 2024, `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`. Código, comentários, nomes e mensagens de erro em português, no estilo do que já existe em `src/gltf*`.
- Dependências permitidas: `serde`, `serde_json`, `roxmltree = "0.21"` (só no Collada). Nenhuma outra, nem em `dev-dependencies`.
- Princípio do pacote: **na dúvida, erro claro ou `None`; nunca resultado enganoso**. Bytes corrompidos nunca causam pânico, estouro de pilha, laço infinito ou alocação desproporcional ao arquivo: aritmética conferida, tamanhos conferidos antes de alocar, nada de recursão sobre dados do arquivo, `Limites` respeitados.
- TDD: teste primeiro, vê falhar, programa, vê passar. Testes de integração em `tests/<formato>_*.rs`, arquivos de teste montados no próprio teste (texto ou bytes), sem arquivos binários novos no repositório.
- Antes de cada commit: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (tudo dentro de `crates/importador`). Os testes que já existem continuam passando.
- Commits pequenos na branch indicada na tarefa, mensagem em português no estilo `feat(importador): ...`. **Nunca `git push`**, nunca `git reset --hard`, nunca mexer fora de `crates/importador` (exceto este plano).
- Cada tarefa mexe só nos arquivos listados nela. Se precisar mudar interface comum, pare e relate.

## Interfaces comuns (Tarefa 1 produz; as outras consomem)

### `src/cena.rs` (módulo público `importador::cena`)

```rust
pub struct Opcoes { pub tolerancias: Tolerancias, pub limites: Limites, pub mm_por_unidade_padrao: f64 } // Default: 1.0; #[non_exhaustive] NÃO (testes usam ..Default::default())
pub struct Limites { /* como hoje, #[non_exhaustive] */ }
pub enum Eixo { X, Y, Z }
pub enum Formato { Glb, Gltf, Obj, Collada, TresDs }
pub struct Cena {
    pub formato: Formato,
    pub nos: Vec<No>, pub raizes: Vec<usize>,
    pub malhas: Vec<Malha>, pub materiais: Vec<Material>, pub texturas: Vec<Textura>,
    pub mm_por_unidade: f64,          // 1000.0 no glTF; unit meter × 1000 no Collada; Opcoes::mm_por_unidade_padrao no OBJ e no 3DS
    pub unidade_informada: bool,      // false quando veio de mm_por_unidade_padrao
    pub eixo_para_cima: Eixo,         // glTF Y; Collada up_axis; OBJ Y (convenção); 3DS Z
    pub avisos: Vec<String>,          // frases em português para o usuário (no máximo 100; o que se repete vai agregado com contagem)
    pub gerador: Option<String>, pub extras: Option<Value>,
}
pub struct No { pub indice_origem: usize /* era indice_gltf */, pub nome, pub pai, pub filhos, pub matriz_local, pub matriz_global,
                pub malha: Option<usize>, pub extras, pub candidata: Option<Candidata>, pub corpos: Vec<Corpo> }
pub struct Corpo { pub triangulos: Vec<usize> /* índices em Malha::triangulos */, pub candidata: Option<Candidata> }
pub struct Malha { pub nome, pub triangulos: Vec<Triangulo>, pub extras }
pub struct Material { pub nome, pub cor_base: [f64; 4], pub textura_cor_base: Option<usize> /* índice em Cena::texturas */, pub extras }
pub struct Textura { pub nome: Option<String>, pub arquivo: Option<String> /* nome/uri como escrito no arquivo; None se embutida */ }

pub enum ErroCena { LimiteExcedido { limite: &'static str, valor: u64, maximo: u64 }, ValorNaoFinito { onde: String },
                    HierarquiaInvalida { no: usize, problema: ProblemaHierarquia } }   // Display em português, impl Error

/// Entrada dos leitores novos: nós na ordem do arquivo, com filhos por índice.
pub struct NoBruto { pub nome: Option<String>, pub filhos: Vec<usize>, pub matriz_local: [f64; 16], pub malha: Option<usize>, pub extras: Option<Value> }
pub struct CenaBruta { pub formato, pub nos: Vec<NoBruto>, pub raizes: Vec<usize>, pub malhas, pub materiais, pub texturas,
                       pub mm_por_unidade: f64, pub unidade_informada: bool, pub eixo_para_cima: Eixo, pub avisos: Vec<String>, pub gerador, pub extras }
/// Confere limites e hierarquia (ciclo, dois pais; sem recursão), põe os nós em pré-ordem, calcula matrizes globais e mede.
pub fn montar(bruta: CenaBruta, opcoes: &Opcoes) -> Result<Cena, ErroCena>;
pub mod matriz { IDENTIDADE, multiplicar, finita, de_trs, ... }   // movido de gltf/matriz.rs, pub(crate)
```

- Matrizes 4x4 em coluna-maior, como hoje. `No::corpos`: vazio quando a malha é um corpo só; com dois ou mais corpos, traz todos (candidata ou não), em ordem do menor índice de triângulo. `No::candidata` é `None` (a medição da malha inteira não vale para uma montagem; cada corpo traz a sua candidata). Com um corpo só, `corpos` fica vazio e `No::candidata` é a medição.
- Medição (`medir_nos`, comum a todos os formatos): `transformar(malha, matriz_global, cena.mm_por_unidade)`, `candidatas::separar_corpos`; com 1 corpo, `medir` na malha inteira (vai para `No::candidata`); com 2 ou mais corpos, `No::candidata = None` e `medir` em cada um. Os triângulos de nó com mais de um corpo contam duas vezes em `max_triangulos_medidos`.
- `gltf` continua exportando `Cena, No, Malha, Material, Opcoes, Limites, ler_glb` (`pub use crate::cena::...`). `ErroGltf` fica como está e ganha `impl From<ErroCena>` (mapeando para as variantes de mesmo nome que já tem).

### `src/recursos.rs` (módulo público `importador::recursos`)

```rust
pub trait Recursos { fn ler(&self, nome: &str, max_bytes: usize) -> Result<Vec<u8>, ErroRecurso>; }
pub enum ErroRecurso { NaoEncontrado, ForaDaPasta, GrandeDemais { maximo: usize }, Es(String) }  // Display pt, Error, Clone, PartialEq
pub struct SemRecursos;                    // sempre NaoEncontrado
pub struct RecursosDaPasta { .. }          // ::nova(pasta: impl Into<PathBuf>)
pub struct RecursosEmMemoria { .. }        // ::novo(), .com(nome, bytes) -> Self
```

- `nome` é o caminho relativo como aparece no arquivo, já decodificado. `RecursosDaPasta` troca `\` por `/`, recusa caminho absoluto, letra de unidade (`C:`), componente `..` e, depois de `canonicalize`, qualquer caminho fora da pasta (`ForaDaPasta`); confere o tamanho pelos metadados antes de ler (`GrandeDemais`).
- Cada leitor cobra os bytes externos de um orçamento: soma (arquivo principal + externos) ≤ `Limites::tamanho_max_bytes`.

### `src/triangular.rs` (`pub(crate)`)

```rust
pub(crate) enum ErroPoligono { Degenerado, NaoSimples }
/// Corte de orelhas no plano do polígono (normal de Newell). Devolve índices em `pontos`, mantendo o sentido do polígono.
pub(crate) fn triangular(pontos: &[[f64; 3]]) -> Result<Vec<[usize; 3]>, ErroPoligono>;
```

- 3 pontos: devolve direto. Área nula, menos de 3 pontos ou valor não finito: `Degenerado`. Não achou orelha: `NaoSimples`. Custo O(n²) com `n` limitado a 100 mil vértices por face (acima disso `NaoSimples`).
- Nos leitores: face `Degenerado` ou `NaoSimples` é **pulada** e contada num aviso agregado ("N faces inválidas foram ignoradas em ..."). A malha fica aberta e a medição tende a `None`, que é o resultado seguro.
- A soma das áreas dos triângulos tem de ser igual à área do polígono (teste com L, U, polígono com vértices colineares, sentido horário e anti-horário, polígono inclinado no espaço).

### `src/candidatas/corpos.rs` (Tarefa 2)

```rust
/// Separa triângulos (já em mm, espaço de destino) em corpos soltos. Devolve, por corpo, os índices dos triângulos
/// (crescentes); corpos ordenados pelo menor índice. Triângulos degenerados não aparecem em corpo nenhum.
pub fn separar_corpos(triangulos: &[Triangulo], tolerancias: &Tolerancias) -> Vec<Vec<usize>>;
```

### Erros e entrada única (`src/lib.rs`, `src/erro.rs`)

```rust
pub enum ErroImportacao { Gltf(ErroGltf), Obj(ErroObj), Collada(ErroCollada), TresDs(Erro3ds),
                          FormatoDesconhecido { extensao: Option<String> }, Es(String) }   // #[non_exhaustive], Display pt, From de cada um
impl Formato { pub fn detectar(extensao: Option<&str>, bytes: &[u8]) -> Option<Formato> }
pub fn ler_bytes(formato: Formato, bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroImportacao>;
pub fn ler_arquivo(caminho: &Path, opcoes: &Opcoes) -> Result<Cena, ErroImportacao>;   // confere o tamanho pelos metadados antes de ler; RecursosDaPasta na pasta do arquivo
```

- `detectar`: começo `glTF` → Glb; `0x4D4D` (little-endian, 2 primeiros bytes `4D 4D`) com extensão `3ds` ou sem extensão → TresDs; conteúdo que começa (depois de BOM e espaços) com `<` e extensão `dae`/sem extensão → Collada; começa com `{` → Gltf; senão pela extensão (`glb`, `gltf`, `obj`, `dae`, `3ds`, sem diferenciar maiúsculas).
- Cada erro de formato tem, além das variantes próprias, `Cena(ErroCena)` e `Recurso { nome: String, erro: ErroRecurso }`, é `#[non_exhaustive]`, `Debug + Clone + PartialEq`, com `Display` em português para o usuário final.

Assinaturas dos leitores (os esqueletos da Tarefa 1 devolvem um erro "ainda não implementado" e são substituídos nas tarefas 3 a 6):

```rust
pub fn gltf::ler_gltf(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroGltf>;
pub fn gltf::ler_glb_com_recursos(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroGltf>;
pub fn obj::ler_obj(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroObj>;
pub fn collada::ler_collada(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroCollada>;
pub fn tres_ds::ler_3ds(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, Erro3ds>;
```

Regra comum de UV (igual à do .glb): um triângulo só leva `uvs` quando o material dele tem textura de cor base e a textura não tem transformação que mude a direção de U (rotação, escala negativa ou diferente entre U e V). Sem isso, `uvs = None` (veio ausente em vez de errado).

---

## Tarefa 1: base comum (branch principal `claude/project-thread-m5t5mt`)

**Arquivos:** cria `src/cena.rs` (+ `src/cena/matriz.rs`, `src/cena/montar.rs` se ajudar), `src/recursos.rs`, `src/triangular.rs`, `src/erro.rs`, `src/obj.rs`, `src/collada.rs`, `src/tres_ds.rs` (esqueletos com o tipo de erro e a função), `tests/cena_montar.rs`, `tests/recursos.rs`, `tests/entrada_unica.rs`; modifica `src/lib.rs`, `src/gltf.rs`, `src/gltf/*.rs`, `tests/gltf_*.rs`, `tests/gltf_comum/mod.rs`, `Cargo.toml` (roxmltree), versiona `Cargo.lock`.

1. Mover tipos, matrizes e `medir_nos` para `cena`, com os campos novos; `gltf` reexporta. `ler_glb` preenche `formato`, `mm_por_unidade = 1000`, `unidade_informada = true`, `eixo_para_cima = Y`, `texturas` (uma por `textures[]` do glTF: nome da textura ou da imagem, `arquivo` = `uri` da imagem quando não é `data:`), `avisos` vazio. Renomear `indice_gltf` → `indice_origem`. Testes atuais adaptados e passando.
2. `ErroCena`, `montar` e testes: pré-ordem, matriz global, ciclo, dois pais, raiz com pai, índice de filho/malha/material fora do intervalo (`ErroCena::IndiceForaDoIntervalo { o_que: &'static str, indice: usize, total: usize }`), `max_nos`, `max_triangulos_medidos`, valor não finito.
3. `medir_nos` com corpos: chama `candidatas::separar_corpos` (já existe como esqueleto que devolve um corpo só; a Tarefa 2 troca o corpo da função). Teste com a função real fica na integração.
4. `recursos` com testes (pasta temporária em `std::env::temp_dir()` com nome único; `..`, absoluto, `C:\`, barra invertida, link simbólico para fora em `#[cfg(unix)]`, arquivo grande demais).
5. `triangular` com os testes de área citados acima (testes de unidade no próprio arquivo).
6. `erro.rs`, `Formato::detectar`, `ler_bytes`, `ler_arquivo`, esqueletos dos leitores, testes de detecção e de `ler_arquivo` com o `tests/dados/exemplo.glb`.

### Notas da Tarefa 1 (feita; para quem consome)

- Assinaturas das "Interfaces comuns" mantidas. `ErroCena` é `#[non_exhaustive]` e `ProblemaHierarquia` mora em `cena` (`gltf` reexporta os dois nomes como antes).
- `montar` descarta nós não alcançáveis a partir de `raizes` (erro só se formarem ciclo), corta `avisos` em 100 (o 100º vira "... e mais N avisos que não foram listados.") e dá `ValorNaoFinito` se `mm_por_unidade` não é finito (positividade é com o leitor).
- `ErroObj`, `ErroCollada` e `Erro3ds` já têm `Cena(ErroCena)`, `Recurso { nome, erro }` (Display: `Não foi possível ler o arquivo externo "nome". <frase do ErroRecurso>`), `From<ErroCena>` e a variante provisória `NaoImplementado` (apague-a ao implementar). `ErroGltf` NÃO ganhou `Recurso`/`UriInvalida`: são da Tarefa 3; o esqueleto `ler_gltf` devolve `RecursoNaoSuportado`, e `ler_glb_com_recursos` ainda só chama `ler_glb`.
- `ErroRecurso` tem frases completas ("O arquivo não foi encontrado."). `RecursosEmMemoria` normaliza os nomes como `RecursosDaPasta` (`\`, `.`, `..`).
- `triangular` tem `MAX_VERTICES` e fica em `mod triangular` com `#[allow(dead_code)]` em `src/lib.rs`: **a Tarefa 4 ou 6 que usar primeiro remove esse `allow`** (se a Tarefa 4/6 não puder mexer em `lib.rs`, o `allow` fica e a revisão remove).
- `cena::medir_nos(nos, malhas, mm_por_unidade, opcoes)` é `pub(crate)`; o glTF a chama com 1000.
- `ler_arquivo`: arquivo maior que `tamanho_max_bytes` dá `ErroImportacao::Es("o arquivo tem N bytes, ...")` (não há variante de limite em `ErroImportacao`).

## Tarefa 2: corpos soltos (worktree; só `src/candidatas/corpos.rs` e `tests/corpos.rs`)

Separar por **topologia de arestas**, não por proximidade de vértices (painéis encostados têm vértices e arestas coincidentes e mesmo assim são corpos diferentes).

1. Soldar vértices por posição com `tol.linear` (grade espacial de `candidatas::grade`/`vetor`, como em `conexo.rs`). Triângulo degenerado (dois vértices soldados iguais, área nula ou valor não finito) não entra em corpo nenhum (não aparece na saída); teste isso.
2. Mapa aresta (par não ordenado de vértices soldados) → triângulos que a usam, com o sentido em que cada um a percorre.
3. Aresta com exatamente 2 triângulos: une os dois (qualquer sentido).
4. Aresta com mais de 2 triângulos (aresta de contato entre painéis): pareamento radial. Para cada triângulo `t` na aresta: direção `d_t` no plano de `t`, perpendicular à aresta, apontando para o terceiro vértice; normal `n_t` pelo sentido dos vértices; o material fica do lado `-s·n_t`, onde `s = +1` se o volume com sinal da malha inteira (soma dos tetraedros com a origem) é ≥ 0 e `-1` se é negativo (malha com as faces viradas para dentro). O par de `t` é o triângulo `u ≠ t` cuja `d_u` é a primeira encontrada girando `d_t` em torno da aresta **para o lado do material** (ângulo em (0, 2π]; ângulo 0, isto é, coplanar sobreposto, conta como 2π). Une `t` com o par.
5. Componentes da união-busca = corpos. Saída determinística.

Testes obrigatórios (`tests/corpos.rs`, caixas montadas com 12 triângulos, em mm):
- uma caixa → 1 corpo; duas caixas afastadas → 2; malha vazia → vazio.
- duas caixas encostadas por uma face inteira (faces coincidentes, mesmos 4 vértices) → 2 corpos.
- tampo 600×400×18 apoiado sobre duas laterais 18×400×700 com arestas e cantos coincidentes (caso do armário) → 3 corpos, e `medir` de cada corpo devolve a chapa certa (18 mm).
- prateleira encostada no meio da face de uma lateral (junção em T, sem aresta em comum) → 2 corpos.
- duas caixas que se tocam só por uma aresta, e só por um vértice → 2 corpos.
- as mesmas montagens com todas as faces invertidas (sentido horário) → mesmos corpos.
- as mesmas montagens com os triângulos embaralhados e com vértices deslocados em menos que a tolerância → mesmos corpos.
- armário completo (2 laterais, base, tampo, fundo, 1 prateleira) numa malha só → 6 corpos, todos candidatas.
- desempenho: 200 mil triângulos (grade de caixas) em menos de 2 s em `--release` (teste `#[ignore]` se demorar em debug).

## Tarefa 3: .gltf com pasta (worktree; `src/gltf.rs`, `src/gltf/*.rs`, `tests/gltf_pasta.rs`, `tests/gltf_comum/mod.rs`)

- `ler_gltf`: JSON direto (aceita BOM UTF-8). `ler_glb_com_recursos`: como `ler_glb`, mas resolve buffers com `uri`. `ler_glb` continua recusando buffer externo (`BufferExternoNaoSuportado`).
- `uri` de buffer: `data:` com `;base64,` (decodificador próprio, com e sem preenchimento `=`, recusa caractere inválido) ou caminho relativo com `%XX` decodificado (UTF-8 inválido depois de decodificar → erro), lido por `Recursos`. Esquemas `http:`, `https:`, `file:` e outros → erro claro. Buffer menor que `byteLength` → erro; maior é aceito (usa só `byteLength`).
- `acessor::Dados` passa a ter um vetor de buffers; no `.gltf`, buffer sem `uri` → `BufferSemDados`.
- Orçamento de bytes externos conforme "Interfaces comuns". Variantes novas em `ErroGltf`: `Recurso { nome, erro }`, `UriInvalida { buffer, motivo }`.
- Testes: o mesmo painel lido como .glb e como .gltf + .bin (por `RecursosEmMemoria`) dá `Cena` igual (menos `formato`); `data:` base64; dois buffers; uri com `%20`; `../segredo.bin` com `RecursosDaPasta` → erro; .bin faltando; .bin truncado; base64 inválido; robustez: truncar o JSON em cada posição não causa pânico.

## Tarefa 4: OBJ (worktree; `src/obj.rs`, `src/obj/*.rs`, `tests/obj_*.rs`)

- Leitura por bytes, linha a linha (LF, CRLF, CR; continuação com `\` no fim; comentários `#`); nomes por `String::from_utf8_lossy`. Números com `str::parse::<f64>` (aceita expoente); número inválido ou não finito → erro com o número da linha.
- `v x y z [w] [r g b]`, `vt u [v] [w]`, `vn` (ignorado), `f` com `v`, `v/vt`, `v//vn`, `v/vt/vn`, índices negativos (relativos ao que já foi lido), índice 0 ou fora do intervalo → erro com a linha. Face com menos de 3 vértices → erro. Faces com mais de 3 lados → `triangular`.
- Nós: começa um nó novo a cada `o` e a cada `g` (o nome do nó é o de `o`; se só há `g`, o de `g`; com os dois, `"objeto/grupo"`); `g` com vários nomes usa o texto inteiro. Faces antes de qualquer `o`/`g` vão para um nó sem nome. Nó sem faces não é criado. Todos são raízes, matriz identidade, uma malha por nó, `indice_origem` = ordem de criação.
- `usemtl nome` → material por triângulo (cria o material pelo nome na primeira vez). `mtllib a.mtl [b.mtl ...]` (o resto da linha também é tentado como um nome só, por causa de nomes com espaço): lê por `Recursos`; se falhar, tenta só o nome do arquivo sem as pastas; se ainda falhar, aviso "o arquivo de materiais X não foi encontrado; os materiais ficaram só com o nome" e segue.
- MTL: `newmtl`, `Kd r g b` (cor base), `d` (alfa) e `Tr` (alfa = 1 − Tr), `map_Kd [opções] arquivo` → `Textura { arquivo }` e `textura_cor_base`. Opções de `map_Kd` reconhecidas e puladas com seus argumentos (`-blendu -blendv -cc -clamp -mm -o -s -t -texres -bm -boost -imfchan -type`); `-s` com U ≠ V ou negativo marca a textura como "U não confiável" → triângulos desse material sem `uvs`. Demais linhas ignoradas.
- `uvs` só quando o material do triângulo tem textura confiável e os três vértices da face têm `vt`.
- `curv`, `curv2`, `surf`, `cstype`, `parm`, `trim`, `hole`, `scrv`, `sp`, `end`, `bmat`, `step`, `deg`, `vp` → `ErroObj::RecursoNaoSuportado { linha, o_que }` (o desenho aprovado diz que curvas e superfícies livres dão erro). `l`, `p`, `s`, `vn` e desconhecidos são ignorados.
- `mm_por_unidade = opcoes.mm_por_unidade_padrao` (conferir finito e > 0, senão erro), `unidade_informada = false`, `eixo_para_cima = Y`. Comentário `# ... SketchUp`/`Blender` etc. na primeira linha pode ir para `gerador` (texto do primeiro comentário, opcional).
- Limites: `tamanho_max_bytes`, `max_nos`, `max_triangulos_lidos`; vértices por face ≤ 100 mil.
- Testes: painel 600×400×18 em quadriláteros → candidata 600×400×18 com `mm_por_unidade_padrao = 1`, e com 1000 quando o arquivo está em metros; mesma cena do .glb equivalente dá as mesmas medidas; face em L (côncava) → área certa; índices negativos; CRLF e continuação; mtl com textura → veio presente; mtl faltando → aviso; dois `o` → dois nós; um objeto com dois painéis → `corpos` com 2 candidatas; cada erro; robustez (truncar em cada byte, bytes aleatórios, linha gigantesca, 1 milhão de `f` degeneradas não estoura limites nem tempo).

## Tarefa 5: 3DS (worktree; `src/tres_ds.rs`, `src/tres_ds/*.rs`, `tests/tres_ds_*.rs`)

- Blocos (id u16 + tamanho u32, little-endian; tamanho inclui o cabeçalho de 6 bytes; conferir que cabe no pai; bloco desconhecido é pulado; percurso sem recursão ou com profundidade limitada pela estrutura fixa do formato).
- `0x4D4D` principal → `0x3D3D` editor → `0x0100` escala mestre (f32), `0xAFFF` material, `0x4000` objeto (nome terminado em NUL) → `0x4100` malha: `0x4110` vértices (u16 n, n×3 f32), `0x4120` faces (u16 n, n×(3 u16 + u16 de marcas)) com sub-blocos `0x4130` material das faces (nome, u16 n, n×u16 índice de face) e `0x4150` suavização (ignorado); `0x4140` UV (u16 n, n×2 f32); `0x4160` matriz local 4×3 f32 (guardada em `extras`, ver abaixo). Luzes (`0x4600`) e câmeras (`0x4700`) ignoradas.
- Material: `0xA000` nome, `0xA020` difusa (sub-blocos de cor `0x0010` 3 f32, `0x0011` 3 u8, `0x0012` 3 u8 linear, `0x0013` 3 f32 linear), `0xA050` transparência (percentual `0x0030` i16 ou `0x0031` f32; alfa = 1 − t/100), `0xA200` mapa de textura → `0xA300` nome do arquivo; `0xA354`/`0xA356` escala U/V, `0xA35C` rotação: escala U ≠ V, negativa ou rotação ≠ 0 → textura "U não confiável".
- **Os vértices do 3DS já estão em coordenadas do mundo.** Por isso cada objeto vira um nó com matriz identidade e os vértices como estão; a matriz `0x4160` não é aplicada.
- Hierarquia: bloco `0xB000` (keyframer) → `0xB002` nó de objeto → `0xB010` (nome, 2×u16 marcas, i16 pai; −1/65535 = sem pai) e `0xB030` (id do nó, u16; se faltar, vale a ordem). Usar **só** para pai/filho dos nós, e só quando cada objeto com malha é citado no máximo uma vez; nomes `$$$DUMMY` viram nós sem malha (nome de `0xB011`). Objeto citado mais de uma vez (instâncias) ou pai inválido/ciclo → hierarquia ignorada (todos raízes) com aviso. As trilhas de animação não são lidas.
- Unidade: o 3DS não informa a unidade de forma confiável. `mm_por_unidade = opcoes.mm_por_unidade_padrao`, `unidade_informada = false`; a escala mestre vai em `Cena::extras` como `{"escala_mestre": x}` e não é aplicada. `eixo_para_cima = Z`.
- Face com índice de vértice fora do intervalo, material de face com nome inexistente ou índice de face fora do intervalo → erro. Mais de um `0x4100` por objeto → malhas somadas no mesmo nó.
- `uvs` conforme a regra comum (material com textura confiável e bloco `0x4140` com o mesmo número de vértices; senão sem `uvs`).
- Testes: montador de blocos no teste; painel → candidata; dois objetos; material por face; UV + textura → veio; hierarquia pai/filho; instância → aviso; objeto único com dois painéis → `corpos`; tamanho de bloco maior que o pai, zero, menor que 6; contagens maiores que o bloco; nome sem NUL; truncar em cada byte; bytes aleatórios depois de `4D 4D`.

## Tarefa 6: Collada (worktree; `src/collada.rs`, `src/collada/*.rs`, `tests/collada_*.rs`)

- `roxmltree::Document::parse_with_options` com `allow_dtd: false` e `nodes_limit` proporcional (por exemplo 4 milhões); entrada precisa ser UTF-8 (tira BOM; UTF-16 → erro claro de codificação). Elementos casados pelo nome local (ignora o namespace). Raiz tem de ser `COLLADA`. Percursos da árvore XML e da cena sem recursão ilimitada (profundidade limitada, por exemplo 256 → erro).
- `asset/unit@meter` (padrão 1.0; finito e > 0) → `mm_por_unidade = meter × 1000`, `unidade_informada = true` (false se não há `unit`). `asset/up_axis` (`X_UP`, `Y_UP` padrão, `Z_UP`). `asset/contributor/authoring_tool` → `gerador`.
- Geometria: `library_geometries/geometry/mesh`. `source` com `float_array` e `technique_common/accessor` (`count`, `stride`, `offset`, `source`; conferir limites antes de alocar; números separados por espaços em branco). `vertices` com `input semantic="POSITION"`. Primitivas: `triangles`, `polylist` (`vcount`), `polygons` (um `p` por polígono; `ph` → erro), `tristrips`, `trifans` (vários `p`); `lines`, `linestrips` ignoradas. `input` com `offset`, `set`; passo do `p` = maior offset + 1. `VERTEX` → posições; `TEXCOORD` de menor `set` → UV (pode vir também dentro de `vertices`). Índice fora do intervalo → erro. Polígonos com mais de 3 lados → `triangular`. `convex_mesh`, `spline`, `brep` → geometria ignorada com aviso.
- Materiais: `primitiva@material` (símbolo) → `instance_geometry/bind_material/technique_common/instance_material` (`symbol` → `target`) → `library_materials/material/instance_effect@url` → `effect/profile_COMMON/technique/(phong|lambert|blinn|constant)/diffuse`: `color` (RGBA) ou `texture@texture` → `newparam` sampler2D → `source` → `newparam` surface → `init_from` → `library_images/image/init_from` (1.4, texto; 1.5, `init_from/ref`); 1.5: `sampler2D/instance_image@url`. `transparent`/`transparency` não são lidos (alfa 1). Símbolo sem ligação → material só com o nome do símbolo. Como a ligação é por instância, a mesma geometria com ligações diferentes vira malhas diferentes (cache por geometria + ligações).
- Cena: `scene/instance_visual_scene@url` (se faltar, a primeira `visual_scene`). `node`: transformações na ordem em que aparecem, multiplicadas: `matrix` (16 números **em ordem de linhas**, converter para coluna-maior; última linha tem de ser 0 0 0 1), `translate`, `rotate` (eixo x y z + ângulo em graus; eixo nulo → erro), `scale`; `lookat` e `skew` → `RecursoNaoSuportado`. `instance_geometry`: a primeira é a malha do nó; as demais viram nós filhos sintéticos (nome da geometria, matriz identidade). `instance_node@url` → cópia expandida do nó apontado (de `library_nodes` ou da cena), com detecção de ciclo (`HierarquiaInvalida`) e teto `max_nos` contado durante a expansão. `instance_controller` → `RecursoNaoSuportado` (pele/morfologia). `instance_camera`, `instance_light`, animações, física: ignorados. `url`/`source`/`target` só locais (`#id`); referência externa → erro claro.
- `indice_origem` = ordem de criação dos nós. `extras` = `None`.
- Testes: painel em `triangles`, em `polylist` com quadriláteros, em `polygons`; `unit meter="0.0254"` (polegadas) e `Z_UP`; matriz em ordem de linhas com translação conferida na `matriz_global`; `translate`+`rotate`+`scale` compostos; material com cor; material com textura (1.4 e 1.5) → veio; a mesma geometria instanciada duas vezes com materiais diferentes; `instance_node` de `library_nodes`; ciclo de `instance_node`; nó com duas `instance_geometry`; um `mesh` com dois painéis → `corpos`; cada erro (`ph`, `skew`, `instance_controller`, índice fora, `float_array` curto, XML inválido, DTD/entidades (bomba de entidades é recusada), raiz errada, UTF-16); robustez: truncar em cada byte; profundidade de 10 mil nós aninhados não estoura a pilha.

## Foco da revisão

1. Arquivo corrompido ou malicioso em qualquer formato: sem pânico, sem estouro de pilha, sem memória ou tempo desproporcional.
2. Corpos soltos: painéis encostados separados corretamente; nunca fundir dois painéis numa candidata errada.
3. Unidades: a mesma peça dá as mesmas medidas em mm em todos os formatos.
4. Collada: ordem das transformações e matriz em ordem de linhas; ligação de materiais por instância.
5. Caminhos de recursos externos não saem da pasta do modelo.
