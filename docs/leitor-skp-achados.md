# Achados do leitor de .skp (etapa 0)

Este documento reúne o que a bateria de `crates/leitor_skp` mostrou sobre a biblioteca **OpenSKP 1.8.0** (MIT, cópia fixa em `third_party/openskp`, `src/` intocado), sobre a veia das chapas (o achado pedido no briefing), sobre as correções feitas depois da revisão independente (Opus, `revisao-etapa0.md`) e sobre os limites escolhidos. Números medidos nesta máquina (4 núcleos, Linux), salvo onde se diz o contrário.

Relatórios: `/mnt/project-files/leitor-skp/relatorio-fixtures.md` (uma linha por fixture, de antes das correções) e `/mnt/project-files/leitor-skp/relatorio-correcoes.md` (o que mudou nesta rodada, com as saídas dos comandos). Arquivos reais: a pasta `/mnt/project-files/leitor-skp/reais` continua **vazia**; a validação com arquivos de verdade ainda não foi feita.

## Resumo

| # | Achado | Gravidade | Situação | Teste |
|---|---|---|---|---|
| 1 | A OpenSKP monta todas as instâncias de um arquivo de 7 KB (8.388.606) antes de qualquer limite ser conferido: 22 s e 7,5 GB de pico | **alta** | **corrigido** (revisão, bloqueante 1) | `protecao.rs::limite_de_instancias_corta_a_montagem_antes_do_fim`, `cancelamento.rs::leitor_que_relata_e_interrompido_pelo_limite_de_instancias`, `achados.rs::reproducao_*` |
| 2 | Bomba de descompressão: o limite de tamanho do arquivo não limita a memória (um VFF de 1,1 MB declara 1 GB) | **alta** | **corrigido** (revisão, bloqueante 2) | `descompressao.rs` (4 testes) |
| 3 | `tempo_maximo` grande (`Duration::MAX`) dava panic na thread de quem chama | média | **corrigido** (revisão, importante 3) | `protecao.rs::prazo_infinito_nao_derruba_o_chamador`, `prazo_zero_esgota_de_imediato` |
| 4 | A conversão (GLB e importador) não tinha ponto de cancelamento, e a documentação dizia que tinha | média | **corrigido em parte** (revisão, importante 4): pontos entre as etapas; dentro do GLB e do importador não há consulta | `cancelamento.rs` (3 testes com ganchos) |
| 5 | A garantia de cancelamento com a OpenSKP real passava mesmo sem cancelamento, e o cancelamento pelo progresso não tinha teste na bateria padrão | média | **corrigido** (revisão, importante 5) | `cancelamento.rs::garantia_o_cancelamento_para_a_thread_real_da_openskp` (cadeia gerada, roda sem fixture) |
| 6 | Vaga devolvida antes da memória da leitura abandonada ser solta | baixa | **corrigido** (revisão, menor 6); sem teste direto (ver abaixo) | — |
| 7 | Fuzz não reprovava panic nem tempo esgotado, e não passava pelo importador | baixa | **corrigido** (revisão, menor 7) | `estragados.rs` |
| 8 | Relatórios: segunda leitura de arquivo que já tinha estourado a memória; pasta de arquivos reais vazia passava em silêncio | baixa | **corrigido** (revisão, menor 8) | `reais.rs` |
| 9 | Uso de `openskp::internal::vff` (API `#[doc(hidden)]`) | baixa | **mantido e registrado** (ver "Dependências de API interna") | — |
| 10 | Mensagens enganosas (recusas da OpenSKP como "arquivo inválido"; texto do importador com "glTF"; comentários errados) | baixa | **corrigido** | `erro.rs`, `protecao.rs::estrutura_profunda_*` |
| 11 | Lacunas de teste (definições, `ler_como_cena` com limites, `Opcoes` com valor zero) | baixa | **corrigido** (exceto `triangulos_expandidos`, ver pendências) | `protecao.rs` |
| 12 | `third_party` entra na CI (`fmt --all`, `clippy --workspace`) e pode quebrar com toolchain novo | informativo | **não corrigido**: exige editar `third_party` (proibido nesta etapa) | — |
| — | A veia das chapas não está quebrada no caminho de UV | informativo (resposta à pergunta do briefing) | confirmado pela revisão | `gerados.rs::chapa_texturizada_chega_ao_importador_com_uv_e_veio` |
| — | Triângulos do verso entram na contagem da OpenSKP | baixa | mantido, com campo separado | `gerados.rs::le_de_volta_o_que_o_escritor_gravou` |
| — | Nenhum panic da OpenSKP nos 194 fixtures nem na fuzz | informativo | mantido | `estragados.rs`, `fixtures.rs` |

## Achado 1: explosão de instâncias (corrigido)

**Arquivo:** `6107d5e68ee7_vff_doubling_chain.skp` (7,2 KB, fixture da OpenSKP). Uma cadeia de componentes que dobra a cada nível: **8.388.606 instâncias** (2²³), contra o limite do produto de 100.000.

**Antes** (medido pela revisão, release): a OpenSKP levava 22,4 s para montar a cena inteira; só então o pacote conferia `instancias_maximas` e recusava. **Pico de memória de 7.544.752 kB (7,5 GB)**. Numa máquina com menos de 8 GB livres, o processo morria por falta de memória (não é panic: o `catch_unwind` não segura).

**Causa:** a OpenSKP relata progresso da montagem (`BuildScene`) a cada 500 instâncias, com `current` igual ao número de instâncias já montadas (`instanced_scene_build.rs:566`). O limite era conferido só depois de a montagem acabar.

**Correção:** o callback de progresso confere `instancias_maximas` no mesmo ponto em que já conferia o cancelamento. Ao passar do limite, a thread sai por `resume_unwind` com a contagem mínima vista, e o erro é `Erro::LimiteDuranteLeitura { grandeza: Instancias, quantidade_minima, limite }`, com a mensagem "O modelo tem mais de N instâncias". A conferência final (exata, `LimiteExcedido`) continua depois da leitura. Não houve mudança em `third_party`.

**Depois** (medido com a sonda `medida_skp`, fora do repositório, release, uma leitura por processo):

| | tempo | pico (VmHWM) | resultado |
|---|---:|---:|---|
| Antes (revisão) | 22.400 ms | 7.544.752 kB | `LimiteExcedido` depois da montagem |
| Depois, leitura | 335,7 ms | 94.888 kB (92,7 MB) | `LimiteDuranteLeitura`, mínimo 100.500 |
| Depois, como cena | 309,0 ms | 94.620 kB (92,4 MB) | o mesmo |

Ou seja, o pico cai de 7,5 GB para cerca de 93 MB, e o tempo de 22 s para cerca de 0,3 s. O mínimo é 100.500 (o relato seguinte ao limite de 100.000).

A reprodução `reproducao_explosao_de_instancias_nao_estoura_a_memoria` (em `achados.rs`, com `OPENSKP_FIXTURES`) perdeu o `#[ignore]`: passa em 0,26 s em release. A versão sem fixture está em `protecao.rs` (cadeia gerada de 16.383 instâncias, com limite de 1.000, para em 1.500 e não chega a 16.383).

## Achado 2: bomba de descompressão (corrigido)

**Arquivo de referência:** `/tmp/sonda_bomba/bomba_1gb.skp` (1.113.091 bytes), um VFF cujo ZIP interno **declara** 1.073.753.222 bytes descomprimidos numa entrada. A OpenSKP aceita até 16 GB por entrada e razão de até 1000:1 (`internal/core.rs:46-47`), e a extração não chama progresso: nem o tempo máximo nem o cancelamento param a thread durante ela.

**Antes** (medido pela revisão): `Ok` em 4,3 s, com pico de 1.911.604 kB (1,9 GB). Pela mesma regra, um arquivo de 16,5 MB que declare 16 GB chegaria a um pico de ~30 GB.

**Correção:** antes de criar a thread, para arquivos VFF (que não são clássicos), o pacote soma os tamanhos **declarados** de todas as entradas do ZIP, com a API pública `openskp::zip::ZipArchive` (a procura do ZIP é a mesma da OpenSKP: `PK\3\4` nos primeiros 4096 bytes). Se a soma passa de `Opcoes::bytes_descomprimidos_maximos`, o erro é `LimiteExcedido { grandeza: BytesDescomprimidos, .. }`, com a mensagem "O modelo ocuparia X na memória ao ser aberto". A soma é de **todas** as entradas, não só da maior (há teste para isso). A OpenSKP limita a saída de cada entrada ao tamanho declarado (`inflate_raw`) e recusa a extração se o tamanho não bater, então conferir o declarado basta.

**Depois** (mesma sonda, release):

| | tempo | pico (VmHWM) | resultado |
|---|---:|---:|---|
| Antes (revisão) | 4.300 ms | 1.911.604 kB | `Ok` |
| Depois, leitura | 3,1 ms | 4.428 kB | `LimiteExcedido { BytesDescomprimidos, quantidade: 1.073.753.222, limite: 1.073.741.824 }` |
| Depois, como cena | 1,0 ms | 4.260 kB | o mesmo |

**Atenção sobre o limite padrão:** a bomba de referência passa do limite de 1 GiB por **11.398 bytes**. Isso é coincidência de escolha de número, não uma margem de segurança: um arquivo de 1 MB que declare 1,05 GB passaria pelo limite padrão e chegaria a um pico de cerca de 2 GB. O limite é **provisório** (ver "Limites escolhidos").

**Os testes** (`tests/descompressao.rs`) montam a bomba em memória, com `write_zip` e os tamanhos reescritos no diretório central (deslocamento 24) e nos cabeçalhos locais (deslocamento 22). Quatro casos: a bomba de 1 GB com o limite padrão; a recusa **antes da thread** (com um leitor injetado que dá panic: se a bomba chegasse lá, o erro seria `FalhaInterna`); a soma das entradas; e um ZIP pequeno que passa da conferência.

## Achado 3: prazo grande (corrigido)

`Instant::now() + opcoes.tempo_maximo` estourava o `Instant` com `Duration::MAX` (o jeito natural de dizer "sem limite"): **panic na thread de quem chama**, depois de a thread já ter sido criada e a vaga reservada, sem sinalizar o cancelamento. Agora é `checked_add`: sem prazo representável, a espera vai até a thread terminar, e o cancelamento continua valendo. `Duration::ZERO` esgota de imediato (também testado).

## Achado 4: pontos de cancelamento (corrigido em parte)

A OpenSKP não tem sinalizador de cancelamento. Os pontos de consulta da thread são:

- **O progresso da OpenSKP.** Relatado na varredura TLV do VFF (`TlvWalk`) a cada 500 registros (`internal/core.rs:862`); no formato clássico, **só uma vez** ao fim da leitura das definições (`LegacyDefs`, `legacy/mod.rs:1454`), o que significa que a leitura clássica inteira não tem ponto de cancelamento; e na montagem da cena (`BuildScene`) a cada 500 instâncias.
- **Entre as etapas da conversão:** antes de montar o GLB e antes de chamar o importador.

**Não há ponto de consulta dentro do GLB nem dentro do importador.** Um modelo grande (o maior fixture converte em 620 ms; um modelo no limite de 4 milhões de triângulos leva bem mais) não é interrompido: quem chama larga a espera, mas a thread só para no ponto seguinte, e a vaga fica ocupada até lá. Isso é a limitação que a documentação agora diz. Para cortar no meio seria preciso mexer no importador (outra etapa).

Os testes de cancelamento entre etapas usam ganchos de teste (`interno_para_testes::Ganchos`), que chamam um observador depois de cada etapa: `cancelamento.rs` prova que o cancelamento antes do GLB não monta o GLB, e que o cancelamento entre o GLB e o importador não chama o importador. Essas duas asserções são as que o mutante "sem ponto de consulta" quebra (ver "Verificação de que os testes pegam regressão").

## Achado 5: garantia de cancelamento (corrigido)

Antes, `garantia_o_cancelamento_para_a_thread_real_da_openskp` usava o fixture de 22 s com prazo de 300 ms e espera de 30 s. Não provava nada: sem cancelamento, a montagem terminaria em 22 s, dentro da espera. Agora usa uma **cadeia gerada** pelo escritor da OpenSKP (2^21 − 1 instâncias, profundidade 20, sem limite de instâncias), com prazo de 300 ms e espera de **2 s** pela thread. Sem o cancelamento, a montagem levaria vários segundos, e o teste falha. Roda na bateria padrão (a CI não tem fixtures).

Os testes com leitor injetado (`cancelamento.rs`) cobrem o caminho do progresso em três casos: prazo (`TempoEsgotado`), limite de instâncias (`LimiteDuranteLeitura`, com mínimo exato de 1.500 no leitor de teste) e sinal de cancelamento (`Cancelado`). Os três confirmam que a thread termina, por um `Drop` que liga a bandeira também durante o `resume_unwind`.

## Achado 6: vaga e memória soltas (corrigido, sem teste direto)

Em leitura abandonada, o resultado (até a cena inteira) e os bytes do arquivo (até 200 MB) saem da memória **antes** da vaga. Antes, a vaga era devolvida primeiro e os bytes só saíam no fim da closure, então uma leitura nova podia começar com a memória da anterior ainda ocupada. No caminho feliz a ordem continua a mesma (vaga antes da entrega, para quem recebe e já lê de novo não esbarrar na própria thread).

**Sem teste direto:** o efeito é de memória, e o contador de leituras não o enxerga. Está coberto pelos testes de vaga (`ocupado.rs`, `cancelamento.rs`) e pela leitura do código. Um teste de verdade precisaria de medição de memória por alocação, que não cabe na bateria padrão.

**Limitação conhecida:** a condição de abandono é `cancelar`, lido pela thread depois da leitura. Se o chamador desistir entre essa leitura e o `send`, o resultado sai depois da vaga. É uma janela de microssegundos e só afeta a memória desse resultado.

## Achado 7: fuzz (corrigido)

A fuzz (`tests/estragados.rs`) agora **reprova** no primeiro caso em que a leitura dá `FalhaInterna` (panic) ou `TempoEsgotado` (travamento), e o proptest reduz o caso antes de mostrar. Cada caso que lê `Ok` também passa por `ler_como_cena`, então o GLB e o importador entram na fuzz (1.563 de 1.564 casos `Ok` chegam à cena; 1 falha na conversão, com erro comum).

Resultado nesta rodada (release, semente fixa): `3000 casos (semente 0x5c1f0a7e2026): 1564 Ok (1563 com cena do importador; 1 com erro na conversão), 1436 erro comum, 0 tempo esgotado, 0 panic`. Debug: 13 s (antes, 4,6 s, porque agora cada caso também passa pelo importador); a bateria inteira continua dentro dos 60 s do briefing.

## Achado 8: relatórios e pasta vazia (corrigido)

- `medir` relê o arquivo com `ler_arquivo` **só** quando a conversão falhou (GLB ou importador). Nos outros erros não relê: uma segunda leitura de um arquivo que estourou o tempo ou a memória só gastaria mais.
- Antes de cada arquivo, espera as leituras anteriores terminarem (até 60 s), para não somar memória.
- `reais.rs` **reprova** quando `LEITOR_SKP_REAIS` está definida e a pasta não tem `.skp`. Verificado: com a pasta vazia de `/mnt/project-files/leitor-skp/reais`, a bateria falha com a mensagem "LEITOR_SKP_REAIS aponta para uma pasta sem arquivos .skp...". Sem a variável, continua pulando.

## Achado 9: dependências de API interna

O pacote usa três funções do módulo `openskp::internal::vff`, marcado `#[doc(hidden)]` na OpenSKP: `valid_header` (cabeçalho `FF FE FF 0E`), `is_legacy` (versão menor que 21) e `extract_version` (o `{x.y.z}` nos primeiros 512 bytes). Ficaram como estão: são três funções triviais, e a troca de versão da OpenSKP quebra na compilação, não em silêncio. **Ao subir a OpenSKP, conferir estas três funções.** Não foi editado `third_party/openskp/VENDORED.md` (a regra proíbe editar `third_party`); o registro é este documento.

Também usa `openskp::zip::ZipArchive` (módulo público, não `hidden`) e `openskp::parser::build_instanced_scene`, `to_instanced_glb` e `observability` (públicos).

**Versão sem número no cabeçalho:** `is_legacy` devolve `false`, e a OpenSKP trata o arquivo como VFF. O relatório agora diz isso no texto (`versão não informada no cabeçalho (tratado como VFF)`), mas o campo `classico` continua `bool` (`false` para esse caso). Um terceiro estado (`formato desconhecido`) seria o correto; fica como pendência.

**Textos fixos da OpenSKP:** a recusa por estrutura (`EstruturaRecusada`) é reconhecida pelo texto da mensagem ("nesting depth exceeds", "instance count exceeds", "declares"). Só a profundidade tem teste direto (`estrutura_profunda_demais_*`, com 258 níveis). Os outros dois textos não têm teste de mensagem: o caso da bomba é pego antes, pela conferência própria, e a recusa por instâncias expandidas (mais de 50 milhões) não foi gerada na bateria. Uma troca de versão pode mudar esses textos: o teste de profundidade pega essa parte.

## Achado 10: mensagens (corrigido)

- **Recusa de estrutura vira `EstruturaRecusada`**, não "arquivo inválido": profundidade acima de 256, mais de 50 milhões de instâncias expandidas e bloco ZIP que se expande de forma anormal são recusas de segurança, não de formato. A mensagem diz "recusado por segurança" e sugere simplificar o modelo.
- **O texto do importador não vai para a tela.** `Erro::Importador` diz "Não foi possível preparar o modelo para uso"; o texto técnico (que pode citar glTF) fica em `detalhe_tecnico()`, para o log. Teste em `erro.rs`.
- **Comentários corrigidos:** `opcoes.rs` (a pilha de 64 MB **não** foi medida), `tests/comum/mod.rs` (são 8 triângulos, não 4).
- O texto de `ArquivoInvalido` continua sugerindo exportar como `.glb` ou `.obj`: é o formato que o usuário pode escolher, não um termo interno.

## Achado 11: lacunas de teste (corrigido)

- Limite de definições: `protecao.rs::limite_de_definicoes_recusa_com_erro_claro`.
- Limites de `ler_como_cena` (triângulos, tamanho do arquivo): `protecao.rs::ler_como_cena_respeita_os_mesmos_limites`.
- `Opcoes` com valor zero: `leituras_simultaneas_maximas: 0` recusa toda leitura com `Ocupado` sem criar thread (`protecao.rs`). A pilha **não** tem mínimo imposto: um valor pequeno faz a OpenSKP estourar a pilha e abortar o processo (não é panic, a proteção não pega). Está documentado em `Opcoes::tamanho_pilha`.
- `triangulos_expandidos` (triângulos contando instâncias) **não tem limite**. O importador não expande instâncias nesta etapa, mas o desenho na tela vai expandir. Fica para a etapa 1.

## Achado 12: CI e `third_party` (não corrigido)

A CI passa a rodar `cargo fmt --all --check` e `cargo clippy --workspace --all-targets -D warnings` no `third_party/openskp`, porque ele é membro do workspace. Hoje os dois passam (toolchain 1.97), mas um toolchain novo com lint novo pode quebrar a CI por código que não podemos editar. A solução (`[lints]`/`#![allow]` ou `rustfmt.toml` dentro de `third_party/openskp`) exige editar `third_party`, que esta etapa proíbe. **Pendência:** decidir isso com o Opus.

## Veia das chapas (resposta à pergunta do briefing)

A medição original (preservada aqui) e a conferência da revisão batem: não há defeito no importador para corrigir.

- **(a) A OpenSKP exporta UV?** Sim. O GLB instanciado escreve `TEXCOORD_0` em toda primitiva (zeros nas sem textura), e as faces texturizadas recebem UV. A revisão conferiu: **1115 de 1115** primitivas do GLB têm `TEXCOORD_0`.
- **(b) O importador descarta UV?** Não. Nos 33 arquivos com primitiva texturizada, o número de triângulos texturizados na OpenSKP é igual ao de triângulos com UV no importador (0 diferenças).
- **(c) Os fixtures têm chapa texturizada?** **Esta é a causa.** Das 256 chapas candidatas, **50 têm veio**, e todas vêm de `23954d5d4034_garden_studio_su2017.skp` (149 chapas, 4 texturas). As outras 32 fixtures texturizadas não têm chapa. As 99 chapas do garden studio sem veio não têm nenhum triângulo com UV, e o importador não dá veio a quem não tem UV.
- **(d) Outro motivo?** Não observado.

**Controle positivo:** uma chapa de 24 × 12 × 0,75 polegadas gerada pelo escritor da OpenSKP (`tests/gerados.rs`) chega ao importador com 8 triângulos com UV, uma candidata, **veio deduzido**, paralelo ao comprimento da chapa, medidas 609,6 × 19,05 mm.

**Pendência:** validar com um .skp real de chapa texturizada, na pasta `reais` (ainda vazia).

## Números de desempenho

Release, com os fixtures (`OPENSKP_FIXTURES=/tmp/openskp-fixtures`, 194 arquivos):

| Medida | Antes | Depois |
|---|---:|---:|
| Bateria de fixtures (`fixtures.rs`, tempo total do teste) | 50,3 s | 2,6 s |
| Fixtures lidos como cena | 193 de 194 | 193 de 194 (o 194º, a cadeia, é recusado por `LimiteDuranteLeitura`) |

O pico de memória da bateria inteira de fixtures (o processo de teste todo) não foi medido separadamente; os picos por arquivo estão na tabela abaixo.

Medidas por arquivo (sonda `medida_skp`, uma leitura por processo, release):

| Arquivo | Modo | Tempo | Pico (VmHWM) | Resultado |
|---|---|---:|---:|---|
| `6107d5e68ee7` (cadeia, 7,2 KB) | leitura | 335,7 ms | 92,7 MB | `LimiteDuranteLeitura` |
| `6107d5e68ee7` (cadeia, 7,2 KB) | cena | 309,0 ms | 92,4 MB | o mesmo |
| bomba de 1 GB declarada (1,1 MB) | leitura | 3,1 ms | 4,3 MB | `LimiteExcedido` (bytes descomprimidos) |
| bomba de 1 GB declarada (1,1 MB) | cena | 1,0 ms | 4,2 MB | o mesmo |
| `c644fc408f03` (maior legítimo, 5,5 MB) | cena | 1.663 ms | 128,4 MB | `Ok`: 108.340 triângulos no importador |

O maior fixture legítimo (5,5 MB) mostra a escala do que é normal: 128 MB de pico. Os limites do produto estão acima disso.

O perfil de compilação **não** foi alterado: a bateria padrão em debug leva cerca de 17 s, e a de fixtures é feita em release.

## Limites escolhidos e por quê

Todos em `crates/leitor_skp/src/opcoes.rs`.

| Limite | Valor | Por quê |
|---|---|---|
| Tamanho do arquivo | 200 MB | **Provisório.** O maior fixture tem 5,5 MB. A OpenSKP lê o arquivo inteiro e monta o modelo depois. Rever com arquivos reais. |
| Bytes descomprimidos (VFF) | 1 GB | **Provisório.** O maior fixture declara 17 MB. Um arquivo de 200 MB com a compressão típica de 10:1 declararia ~2 GB, e esse limite o recusaria: é a decisão a rever com arquivos reais. A bomba de referência passa do limite por 11 KB. |
| Tempo máximo | 30 s | Igual ao `leitor_dwg`. A maioria das leituras leva menos de 1 ms; o maior fixture converte em 0,6 s. |
| Triângulos (definições) | 4.000.000 | Igual ao `max_triangulos_lidos` do importador. |
| Instâncias | 100.000 | Igual ao `max_nos` do importador. Agora é conferido na montagem (achado 1), a cada 500 instâncias. |
| Definições | 100.000 | Folga em relação às instâncias. |
| Texturas | 1.000 e 512 MB somados | Folga para um modelo com fotos de madeira. |
| Pilha da thread | 64 MB | Igual ao `leitor_dwg`. **Não medida** a profundidade real de recursão da OpenSKP. |
| Leituras simultâneas | 1 | Igual ao `leitor_dwg`: uma thread abandonada pode segurar memória. |
| Cancelamento | fatias de 25 ms | O chamador vê o cancelamento e o prazo em até 25 ms. |

## Verificação de que os testes pegam regressão

Foram desfeitas, uma de cada vez, sete correções (em uma cópia de `lib.rs` restaurada ao fim; o arquivo foi conferido byte a byte depois). Resultado:

| Mutação (o que se desfaz) | Pego por |
|---|---|
| Sem ponto de consulta antes do GLB | `cancelamento::cancelamento_antes_do_glb_*` (esta pegou só depois de eu corrigir uma asserção vazia do próprio teste) |
| Sem ponto de consulta antes do importador | `cancelamento::cancelamento_entre_glb_e_importador_*` |
| Prazo com soma (estoura com `Duration::MAX`) | `protecao::prazo_infinito_*` |
| Sem pré-checagem de bytes descomprimidos | `descompressao` (3 dos 4 testes) |
| Sem limite de instâncias no progresso | `protecao::limite_de_instancias_corta_*`, `cancelamento::leitor_que_relata_*_limite_de_instancias` |
| Progresso não cancela | `cancelamento::garantia_*` e outros 5 |
| Soma trocada pelo maior | `descompressao::a_soma_das_entradas_*` |

## Pendências

1. **Decidir o limite de bytes descomprimidos** (1 GB provisório) com arquivos reais. Um VFF de 200 MB legítimo pode declarar ~2 GB.
2. **Validar o veio com arquivos reais** de chapa de madeira texturizada, na pasta `/mnt/project-files/leitor-skp/reais` (hoje vazia).
3. **Medir o pico por arquivo real** e rever o limite de 200 MB e a pilha de 64 MB (não medida).
4. **Cancelamento dentro do GLB e do importador:** não há ponto de consulta. Para cortar no meio, o importador precisa de um gancho (etapa 1, ou outra correção do importador).
5. **`triangulos_expandidos` sem limite** (etapa 1, quando o desenho expandir as instâncias).
6. **Formato desconhecido:** o relatório trata a versão ausente como VFF, sem terceiro estado.
7. **CI e `third_party`** (achado 12): decidir com o Opus como isolar o `third_party` do `fmt` e do `clippy` do workspace.
8. **Parecer jurídico** sobre a engenharia reversa antes de vender com o leitor ligado (ver `docs/leitor-skp-licencas.md`).
