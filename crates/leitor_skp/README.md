# leitor_skp

Leitor de arquivos .skp (modelos 3D de programa de modelagem) **somente leitura**: abre o arquivo com a biblioteca OpenSKP, com limites, tempo máximo, cancelamento e proteção contra panic, e leva o modelo à `importador::Cena` **pela conversão direta** (etapa 1, sem GLB). Na etapa 2 o leitor entrou na importação do programa (crate `editor`, feature `skp`), com cancelamento e progresso até o fim da medição.

## Biblioteca e licença

- **OpenSKP 1.8.0**, de Ahsan Mehmood, licença **MIT** (`third_party/openskp/LICENSE`), Rust puro e sem dependências. Cópia **fixa** em `third_party/openskp`, origem e commit em `third_party/openskp/VENDORED.md`. O `src/` não é editado; correção nossa vai neste pacote.
- **Aviso:** a OpenSKP é **engenharia reversa do formato .skp feita por terceiro**, sem afiliação com o fabricante do formato. Antes de vender o programa com este leitor ligado, é preciso **parecer jurídico**. Detalhes em [docs/leitor-skp-licencas.md](../../docs/leitor-skp-licencas.md).

## O que o pacote entrega

- `ler_bytes` / `ler_arquivo`: lê o .skp e devolve a `Leitura` (a cena da OpenSKP, com instâncias preservadas, e o `Relatorio`).
- `ler_como_cena` / `ler_arquivo_como_cena`: a mesma leitura, mais a conversão direta para a `importador::Cena` (módulo `conversao`), tudo dentro dos mesmos limites. A cena guarda nomes, etiquetas, atributos dinâmicos, dicionários, ocultos, frente e verso (ver abaixo).
- `ler_como_cena_acompanhado` / `ler_arquivo_como_cena_acompanhado`: a mesma leitura, com um `importador::Acompanhamento` (cancelamento e progresso, do arquivo até a montagem da cena). É o que o programa usa.
- `ler_como_cena_pelo_glb`: o caminho antigo, pelo GLB. Perde o que o GLB não carrega. Só para comparação e diagnóstico.
- `Opcoes`: limites e escolhas (tamanho do arquivo, tempo, cancelamento, limites de saída, bytes descomprimidos). O `Default` traz os valores do produto.
- `leituras_em_andamento()`: leituras ativas no processo, incluindo as que foram abandonadas e ainda não terminaram.
- `Erro` com mensagens em português, para a tela. O detalhe técnico fica em `detalhe_tecnico()`, para o log.

## Como a leitura é protegida

1. **Antes de ler:** tamanho do arquivo (`tamanho_maximo_arquivo`, 500 MB no VFF; 256 MB no clássico, `TAMANHO_MAXIMO_CLASSICO`). O item dentro do projeto (512 MB, `arquivo::Limites::max_entrada`) é outro limite, do programa, e não é este. Cabeçalho `FF FE FF 0E`.
2. **Bomba de descompressão:** num VFF (SketchUp 2021 ou mais novo), a soma dos tamanhos **declarados** das entradas do ZIP interno tem de caber em `bytes_descomprimidos_maximos` (2 GB). Isso acontece **antes** da thread e antes de a OpenSKP descomprimir qualquer coisa. O clássico (até 2020) não passa por esta conta, e nenhum clássico grande foi medido. No limite, o pico de memória projetado na importação completa é de uns 8 GB lido em peças e 10 GB lido inteiro (estimativa: 4 e 5 vezes os 2 GB declarados).
3. **Thread própria**, com pilha de `tamanho_pilha` e `catch_unwind`: panic vira `FalhaInterna`, o processo segue.
4. **Tempo e cancelamento:** quem chama espera em fatias de 25 ms. Passado `tempo_maximo` (ou com o `cancelamento` ligado), devolve `TempoEsgotado` ou `Cancelado`, e a thread para no próximo ponto de consulta, inclusive na montagem (medição de chapas). `Duration::MAX` quer dizer sem prazo.
5. **Limite de instâncias durante a montagem:** a OpenSKP relata progresso a cada 500 instâncias, e o pacote interrompe a leitura ao passar de `instancias_maximas` (`LimiteDuranteLeitura`).
6. **Limites de saída** depois da leitura: triângulos (10 milhões, `TRIANGULOS_MAXIMOS`), instâncias, definições, texturas e bytes de textura (`LimiteExcedido`).
7. **Conversão:** a conversão direta e a montagem da cena (medição de chapas) rodam na mesma thread. Há pontos de consulta a cada mil nós e malhas, e antes e depois da conversão. A montagem (`montar`) confere o cancelamento antes de medir cada nó, então um cancelamento no meio da medição para em um nó (testado: menos de 1 s num modelo grande).
8. **Orçamento de medição:** `Limites::max_triangulos_medidos` (no importador) limita os triângulos medidos e os índices de corpos de cada nó, cópias inclusive. Estourar o orçamento não é erro: a cena vem com `medicao_incompleta` (`nos_sem_medir`, `limite`). A tela de importação mostra o aviso; reabrir um projeto ainda não avisa.

## O que a cena guarda (`extras.skp`)

- **Nó:** `definicao`, `nome_gerado`, `etiqueta` (layer), `etiqueta_oculta`, `oculto`, `visivel`, `guid`, `posicao_mm`, `atributos_dinamicos` (o dicionário `dynamic_attributes`) e `dicionarios` (os demais). Ocultos e etiquetas ocultas **entram** na cena, marcados; quem decide mostrar é a tela. `oculto` e `etiqueta_oculta` são do próprio nó; `visivel` é o efetivo (falso se o nó ou um ancestral está oculto ou em etiqueta oculta). Faces ocultas no nível da face **não entram**, porque a OpenSKP não as entrega por padrão.
- **Malha:** `id`, `variant_key`, `definition_id`, `material_herdado`, `veio_nao_confiavel` e `verso` (`{material, triangulos, unpainted_back}` por primitiva). `Malha.triangulos` leva **só a frente**; o verso fica nos extras.
- **Verso pintado com a frente sem pintura:** uma face invertida pintada só pelo lado de trás (`unpainted_back`) sai com o material e o UV do verso na frente, com aviso ("triângulo(s) de face invertida pintados só no verso: usado o material do verso."). Os pares de frente e verso se acham pelas posições dos vértices (quantizadas em 1 µm). Pintura na frente nunca é trocada pela do verso.
- **Veio:** um triângulo tem `uvs` quando o material dele tem textura. Numa primitiva com pintura herdada do grupo ou componente, o triângulo mantém `uvs` (para a vista 3D desenhar a textura), mas recebe `uv_para_veio = false` se o UV for a projeção padrão da OpenSKP (U e V alinhados aos eixos da projeção, comparados por triângulo). Um UV posto pelo usuário (face girada) fica com `uv_para_veio = true`. Quando algum triângulo herdado recebe `uv_para_veio = false`, a malha marca `veio_nao_confiavel`. Caso residual: face própria de mesmo nome com UV padrão perde o veio.
- **Cor:** `cor_base` vai em **sRGB**, como a OpenSKP guarda (byte / 255). O glTF guarda o fator em linear e o importador o converte para sRGB na leitura: um cinza que é 128 em sRGB sai como 128 nos dois formatos (na etapa 1 o .skp ia em linear; ver a etapa 2 nos achados). Com textura, `cor_base` não multiplica a imagem: `textura_cor_base` diz qual imagem desenhar.
- **Unidades:** metros, Y para cima, como o glTF. As páginas (câmeras) ficam em polegadas e Z para cima; `posicao_mm` está nos eixos do SketchUp (Z para cima).
- **Cena:** `paginas`, `limites` e `entidades_raiz_nao_lidas` (com aviso para arquivo clássico lido em parte). `gerador` é `SketchUp (versão X)`; a versão só entra se é de dígitos e pontos (até 64 caracteres).
- Dados ruins (índice fora do intervalo, coordenada ou UV não finita, índices que não formam triângulo) são descartados ou ficam sem UV, com aviso agregado. Matriz de nó não finita vira identidade, e malha ou material referenciado e ausente vira aviso.

Os detalhes e os números estão em [docs/leitor-skp-achados.md](../../docs/leitor-skp-achados.md).

## Erros para o usuário

| Erro | Quando |
|---|---|
| `NaoAbriu`, `NaoEArquivo`, `ArquivoMudou` | disco |
| `Ocupado` | leitura anterior, abandonada, ainda terminando |
| `ArquivoGrande` | passa de `tamanho_maximo_arquivo` |
| `ArquivoInvalido` | não é um .skp que a OpenSKP abre |
| `EstruturaRecusada` | a OpenSKP recusou por aninhamento, instâncias ou bloco ZIP anormal |
| `TempoEsgotado`, `Cancelado` | prazo ou cancelamento |
| `LimiteExcedido` | passou de um limite de saída (contagem exata, ou bytes descomprimidos antes de ler) |
| `LimiteDuranteLeitura` | a montagem passou de `instancias_maximas` e foi interrompida (contagem mínima) |
| `FalhaInterna` | panic capturado |
| `Conversao`, `Importador` | a cena do importador não aceitou o modelo (o texto técnico fica no log) |

## Como rodar os testes

```
cargo test -p leitor_skp
cargo clippy -p leitor_skp --all-targets -- -D warnings
cargo fmt -p leitor_skp -- --check
```

A comparação entre a conversão direta e o GLB nos fixtures (`tests/comparacao.rs`) afirma só que o direto converte tudo o que o GLB converte e que o UV do direto não passa do GLB. O resto é relatado:

```
OPENSKP_FIXTURES=/tmp/openskp-fixtures LEITOR_SKP_RELATORIO=<arquivo.md> \
  cargo test --release -p leitor_skp --test comparacao -- --nocapture
```

A bateria padrão não precisa de arquivo nenhum: usa .skp gerados pelo próprio escritor da OpenSKP (inclusive uma cadeia de componentes, para o prazo e o limite de instâncias, e uma bomba de descompressão montada em memória). A fuzz tem semente fixa (`LEITOR_SKP_CASOS` muda a quantidade). Os testes que olham o contador global de leituras ficam em `tests/cancelamento.rs` e `tests/ocupado.rs`, cada um com seu binário ou seu mutex.

Com os fixtures da OpenSKP (194 arquivos, fora do repositório), rodar em release, que é o caminho do relatório:

```
OPENSKP_FIXTURES=/tmp/openskp-fixtures LEITOR_SKP_RELATORIO=<arquivo.md> \
  cargo test --release -p leitor_skp --test fixtures -- --nocapture
```

Com arquivos reais (nunca entram no repositório; a saída é anônima, sem nomes nem conteúdo):

```
LEITOR_SKP_REAIS=<pasta> LEITOR_SKP_RELATORIO=<arquivo.md> \
  cargo test --release -p leitor_skp --test reais -- --nocapture
```

Com `LEITOR_SKP_REAIS` definida, uma pasta **sem arquivos .skp reprova** a bateria: a variável foi pedida de propósito. Sem a variável, a bateria pula.

Medida de memória por etapa (só mede; o programa não muda): com `LEITOR_SKP_REAIS=<pasta>` e `LEITOR_SKP_RELATORIO=<arquivo.md>`, o comando `cargo test --release -p leitor_skp --locked --test memoria -- --ignored --nocapture memoria_dos_arquivos_reais` mede cada arquivo da pasta, num processo filho por arquivo, e grava uma tabela (vivos, pico e residente por etapa). Para a importação pelo caminho do produto, o mesmo com `cargo test --release -p editor --locked --test memoria_da_importacao -- --ignored --nocapture memoria_da_importacao_reais`, que também salva, reabre e compacta o `.glb`; `LEITOR_SKP_RODADAS=5` (de 1 a 9) repete cada arquivo e dá o maior valor de memória e a mediana do tempo. A saída é anônima, como a da bateria acima. Sem `LEITOR_SKP_REAIS`, os dois escrevem NÃO RODOU e passam. O gerado grande (400 definições x 1000 faces, num processo filho) roda com `cargo test --release -p leitor_skp --locked --test memoria -- --ignored --nocapture memoria_do_gerado_grande`, e as impressões do corpus público com o mesmo comando trocando o nome do teste por `impressoes_do_corpus` (com `LEITOR_SKP_RELATORIO`, gravam).

Inventário do arquivo (só mede; o programa não muda): de que é feito o peso de um .skp (geometria, texturas, miniaturas e resto, compactado e descompactado), quantas peças se repetem no modelo aberto, quantas faces aparecem e quantas ficam ocultas (marcador de oculta, instância oculta ou etiqueta desligada), e o tamanho das imagens dos materiais (imagem igual conta uma vez, com medida de PNG e JPEG). Sai só número e categoria, sem nome nem id. Com arquivos reais: `LEITOR_SKP_REAIS=<pasta> LEITOR_SKP_RELATORIO=<arquivo.md> cargo test --release -p leitor_skp --locked --test inventario -- --ignored --nocapture inventario_dos_reais`. Sem `LEITOR_SKP_REAIS`, escreve NÃO RODOU e passa; um arquivo que não entra reprova o teste no fim, depois de gravar o relatório.

## Regra: arquivos reais nunca entram no repositório

Arquivos .skp de clientes ou de usuários **nunca** são copiados para o repositório, nem os nomes, nem o conteúdo (camadas, textos, medidas) em código, testes ou documentos. Os testes reais leem direto da pasta indicada, e os relatórios mostram só números e categorias de erro. O `.gitignore` da raiz também barra `*.skp`.

## Marca

Escrevemos só que o programa **abre arquivos .skp**. Não usamos marcas, logotipos nem termos de compatibilidade de produtos de terceiros nos textos ao usuário.
