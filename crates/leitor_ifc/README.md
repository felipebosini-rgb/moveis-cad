# leitor_ifc

Leitura protegida de arquivos IFC (STEP `.ifc`, `.ifczip` e a detecção de IFC5 em JSON, que é recusado) para o
programa. Usa a [ifc-lite](https://github.com/LTplus-AG/ifc-lite) 33.0.0 (MPL-2.0) por baixo, fixada com `=33.0.0`.

Esta é a etapa 0: só lê e mede. Não altera o modelo, o app nem a tela. Relatório completo em
`docs/leitor-ifc-etapa0.md`; licenças em `docs/leitor-ifc-licencas.md`.

## Uso

```rust
use leitor_ifc::{ler_arquivo, Opcoes};

let leitura = ler_arquivo("modelo.ifc", &Opcoes::default())?;
println!("{} elementos", leitura.relatorio.elementos_construcao);
```

- `ler_arquivo(caminho, &Opcoes)` e `ler_bytes(bytes, &Opcoes)` devolvem `Leitura { texto, relatorio, malhas }`.
- `Opcoes::default()` põe os limites (tempo, entidades, profundidade, triângulos e memória por objeto, bytes das malhas do
  modelo, razão de compressão, aviso de memória) e deixa a geometria desligada. Ligue com `gerar_geometria = true`.
  Com a geometria ligada, as aberturas (vazios) são aplicadas por padrão (`aplicar_vazios = true`); `aplicar_vazios = false`
  (ou `--sem-vazios` no relatório) desliga, com menos triângulos e menos tempo. Com vazios ligados, os `IfcOpeningElement`
  não viram malha, e um elemento com mais de 256 aberturas (`aberturas_maximas_por_hospedeiro`) sai da malha sem os vazios,
  com aviso.
- Por objeto (elemento de construção): até 2 milhões de triângulos, memória de saída de 252 bytes por triângulo e 8 GiB de
  trabalho (cópias da montagem). O objeto que passa de um desses tetos **não entra na malha**: vira falha dele no
  relatório (tipo, GlobalId e motivo), e o arquivo segue. O teto total das malhas é de 800 MB guardados (posições,
  normais e índices): passou disso, a leitura falha com `LimiteExcedido` (`MemoriaDasMalhas`).
- As posições de `MalhaLida` são `f32` **relativas** a `origem_mm` (`f64`, o centro da caixa do objeto, em mm no sistema
  do projeto). `MalhaLida::ponto_mm(i)` devolve o ponto do mundo em `f64`. A RTC do modelo é pedida à biblioteca, então
  um modelo longe da origem (georreferenciado) não perde precisão no `f32`.
- Os erros são `Erro`, com mensagens em português. Os limites do arquivo viram `Erro::LimiteExcedido` com o tipo
  (`Limite::Entidades`, `ProfundidadeReferencias`, `TamanhoDescompactado`, `MemoriaDasMalhas`). Os de objeto
  (`TriangulosPorObjeto`, `MemoriaPorObjeto`, `TrabalhoPorObjeto`) viram falha do elemento no relatório, não erro do
  arquivo. `MemoriaPorObjeto` é a recusa de um elemento cuja saída de montagem passa do teto de memória da sua conta.
- A leitura roda numa thread própria. Quem chama espera no máximo `tempo_maximo`; depois recebe `TempoEsgotado`, o
  cancelamento vai para a thread (inclusive para a montagem do elemento que está em curso) e a vaga só volta quando ela
  termina. Com `leituras_simultaneas_maximas` leituras ainda em andamento, a nova chamada dá `Ocupado`.

## Conversão (etapa 1, PRs 2 e 3)

`leitor_ifc::conversao` transforma a leitura em objetos nativos do `modelo` (níveis, ambientes, cômodos, paredes, aberturas,
pisos e forros) e em referências com malha (`ObjetoMalha`, PR 3): o que não vira nativo e tem malha vira referência, com um
.glb da forma. A conversão não grava nada sozinha.

```rust
use leitor_ifc::{Opcoes, OpcoesConversao, converter_arquivo};

let c = converter_arquivo("modelo.ifc", &Opcoes::default(), &OpcoesConversao::default())?;
println!("{} paredes, {} referências, {} .glb", c.paredes.len(), c.referencias.len(), c.glbs_distintos());
// aplicar chama o registrador uma vez por .glb distinto (na etapa 2: Documento::adicionar_recurso)
let resumo = projeto.transacao("importar IFC", |tx| {
    c.aplicar(tx, &mut |bytes, nome| registrar_glb(bytes, nome))
})?.0;
```

- `aplicar(tx, registrar)` recebe `registrar: FnMut(&[u8], &str) -> Result<Recurso, E>`, chamado **uma vez por .glb distinto**
  (o nome passado é `<nome>.glb`). Devolve `Result<ResumoAplicacao, ErroAplicacao<E>>`: `Modelo` (do `modelo`) ou `Registro` (do
  registrador). Na etapa 2, o registrador é `Documento::adicionar_recurso(bytes, "glb", nome)`.
- `Conversao` traz as listas, `pendentes_de_referencia` (com o motivo), `referencias` (`ReferenciaLida`: Id, nome, tipo IFC,
  GlobalId, ambiente, `posicao` e o .glb compartilhado), `avisos` (`IR001`...`IR022`) e `relatorio` (contagens por tipo;
  `lidos = nativos + referência + ignorados`, onde referência só conta o que virou `ObjetoMalha`).
- Referências: a malha é gerada só para os pendentes, com os limites da leitura (`Opcoes::geometria`). A malha guarda posições
  locais em mm; a translação do objeto (`posicao`) é `origem_mm` menos o deslocamento do arquivo, e o z é relativo ao nível do
  ambiente (como o `Movel`: o nível do ambiente é subtraído). O .glb sai em metros e com Y para cima. Os .glb iguais (mesma forma,
  mesmo tipo IFC) são guardados uma vez (`Arc<[u8]>`). Aberturas não têm malha própria: o furo é da malha da parede.
- A conversão roda na mesma proteção da leitura (thread, tempo máximo, panic vira `Danificado`, mesma vaga).
- Ids: GlobalId do IFC quando válido e único; senão um Id determinístico pelo registro. `aplicar` duas vezes cria Ids novos
  onde já há objeto (aviso `IR012`). Os .glb já presentes no projeto (mesmo hash) são reaproveitados: a segunda aplicação não
  repete recursos.
- O que não volta no round-trip (sentido de abertura, material de piso e forro) e a regra de deslocamento estão em
  `docs/leitor-ifc-conversao.md`, junto com a seção "Referências (PR 3)", a tabela de motivos e de avisos e os números do corpus.

## Exemplo de relatório

```
cargo run --release -p leitor_ifc --example relatorio -- --geometria --formato markdown <arquivo ou pasta>...
```

Lê os arquivos (pastas não são percorridas recursivamente) e mostra esquema, aplicativo, entidades, elementos, falhas,
triângulos e tempos. `--formato json` e `--com-nomes` também existem.

## Testes

```
cargo test -p leitor_ifc
RUST_MIN_STACK=524288 cargo test -p leitor_ifc --lib --tests
```

Testes que precisam de arquivos grandes ou demorados ficam `#[ignore]`:

- `corpus_completo`: lê o corpus grande. Precisa de `LEITOR_IFC_CORPUS` com as pastas (separadas por `:`), e cada pasta tem
  de ter os arquivos diretamente dentro (não lê subpastas). Baixe os arquivos com `ferramentas/baixar-corpus.sh` (ou `.ps1`),
  que confere o sha256 de cada um.
- `fuzz_100_mil`: 100 mil casos de arquivos estragados, semente fixa. Reprova em panic e em tempo esgotado.
- `arquivo_grande`: gera um IFC de ~235 MB em `temp` e mede tempo e pico de memória.
- `reais`: lê a pasta indicada em `LEITOR_IFC_REAIS` (ex.: `/mnt/project-files/leitor-ifc/reais/`, que ainda não existe).
  Sem a variável, passa sem ler nada.
- `conversao_corpus`, teste `corpus_grande_mede_e_confere_a_meta`: converte Duplex_A, Clinic_Architectural e Esplanades_AR
  (com `LEITOR_IFC_CORPUS`), imprime a tabela, confere que cada arquivo aplica e valida e que as paredes nativas ficam no piso do
  arquivo (Clinic 80%, Duplex 60%, Esplanades 62%). A meta de 80% do plano só é atingida pelo Clinic (ver
  `docs/leitor-ifc-conversao.md`).
- `conversao_corpus`, teste `corpus_grande_sem_pontas_em_angulo_mede_a_opcao`: mede o corpus com `aceitar_pontas_em_angulo`
  desligada, só para comparação.
- `georreferencia`, teste `esplanades_caixas_com_e_sem_vazios_e_vertices_dentro_da_caixa`: precisa de `LEITOR_IFC_CORPUS`
  com o `Esplanades_AR.ifc`. Os sintéticos deslocados (km) rodam no `cargo test` normal.

O corpus pequeno versionado fica em `tests/dados/publico/`, com a atribuição em `ATRIBUICAO.md` (CC BY 4.0). No `.gitattributes`
da raiz, esses arquivos têm `-text`, para o git não converter as quebras de linha.

Os testes de referências (PR 3) rodam no `cargo test` normal: `referencias` (caixa do .glb lida pelo `importador` a 0,5 mm,
dedup, georreferenciado a 6,6 km, registrador chamado uma vez por .glb; cota relativa ao nível, pavimento de elemento agregado,
ciclo de agregação, porta sem vão, terreno com corpo, aplicar duas vezes com referências). `conversao_casos`: parede rebaixada
com o Id do GlobalId sem `IR004`, parede com 300 aberturas (`IR022`), `aplicar_vazios = false`. A ida e volta do PR 3 (com o
mesmo Id do vão sem folha) e o fuzz de 2.000 casos pela conversão também.
- `conversao_corpus`, teste `corpus_grande_ids_e_niveis_das_referencias` (ignorado, com `LEITOR_IFC_CORPUS`): `IR004` igual
  aos GlobalIds repetidos do arquivo, todo Id de referência é o UUID do GlobalId, e nenhuma referência sem pavimento.

Os testes da correção do PR 2 rodam no `cargo test` normal: `regressoes_geometria` (unidades, placements, vãos, níveis,
cômodos, tetos de medida), `conversao_ida_e_volta` (teste 9: aplicado e validado pelo `modelo`) e `propriedades_memoria` (pico de
memória das propriedades, medido com `VmHWM`). `tempo_esgotado` e `ocupado` ficam em binário próprio porque a vaga de leitura é do
processo.

Os testes dos limites de memória e de trabalho por objeto, do teto total de bytes, das aberturas por elemento e do
cancelamento na montagem e no recorte rodam no `cargo test` normal. O do caminho paralelo do rayon (`tests/paralelo.rs`) é
só para Linux, porque conta as threads do processo em `/proc`.

Números medidos e o item a item da revisão estão em `docs/leitor-ifc-etapa0.md` (seções 15 e 16).
