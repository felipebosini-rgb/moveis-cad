# Achados do leitor de .skp (etapas 0 e 1)

Este documento reúne o que a bateria de `crates/leitor_skp` mostrou sobre a biblioteca **OpenSKP 1.8.0** (MIT, cópia fixa em `third_party/openskp`, `src/` intocado), sobre a veia das chapas (o achado pedido no briefing), sobre as correções feitas depois da revisão independente (Opus, `revisao-etapa0.md`) e sobre os limites escolhidos. Números medidos nesta máquina (4 núcleos, Linux), salvo onde se diz o contrário.

Relatórios: `/mnt/project-files/leitor-skp/relatorio-fixtures.md` (uma linha por fixture, de antes das correções) e `/mnt/project-files/leitor-skp/relatorio-correcoes.md` (o que mudou nesta rodada, com as saídas dos comandos). Arquivos reais: tamanho, tempo e memória foram medidos em três arquivos reais em 25/12/2026 (seção "Arquivos reais"), fora da pasta do repositório; falta validar o veio.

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

**Atenção sobre o limite padrão:** a bomba de referência passa do limite de 1 GiB por **11.398 bytes**. Isso é coincidência de escolha de número, não uma margem de segurança: um arquivo de 1 MB que declare pouco menos de 1 GB passa pelo limite padrão e chega a um pico de cerca de 2 GB só na leitura. Com as medidas de 25/12/2026 (ver "Arquivos reais"), o limite de 1 GB fica (limite da época; hoje em "Limites escolhidos"); o pico de memória continua a ser baixado (pendência 1).

**Os testes** (`tests/descompressao.rs`) montam a bomba em memória, com `write_zip` e os tamanhos reescritos no diretório central (deslocamento 24) e nos cabeçalhos locais (deslocamento 22). Quatro casos: a bomba de 1 GB (limite da época; hoje em "Limites escolhidos") com o limite padrão; a recusa **antes da thread** (com um leitor injetado que dá panic: se a bomba chegasse lá, o erro seria `FalhaInterna`); a soma das entradas; e um ZIP pequeno que passa da conferência.

## Achado 3: prazo grande (corrigido)

`Instant::now() + opcoes.tempo_maximo` estourava o `Instant` com `Duration::MAX` (o jeito natural de dizer "sem limite"): **panic na thread de quem chama**, depois de a thread já ter sido criada e a vaga reservada, sem sinalizar o cancelamento. Agora é `checked_add`: sem prazo representável, a espera vai até a thread terminar, e o cancelamento continua valendo. `Duration::ZERO` esgota de imediato (também testado).

## Achado 4: pontos de cancelamento (corrigido em parte)

A OpenSKP não tem sinalizador de cancelamento. Os pontos de consulta da thread são:

- **O progresso da OpenSKP.** Relatado na varredura TLV do VFF (`TlvWalk`) a cada 500 registros (`internal/core.rs:862`); no formato clássico, **só uma vez** ao fim da leitura das definições (`LegacyDefs`, `legacy/mod.rs:1454`), o que significa que a leitura clássica inteira não tem ponto de cancelamento; e na montagem da cena (`BuildScene`) a cada 500 instâncias.
- **Entre as etapas da conversão:** antes de montar o GLB e antes de chamar o importador.

**Não há ponto de consulta dentro do GLB nem dentro do importador.** Um modelo grande (o maior fixture converte em 620 ms; um modelo no limite de 4 milhões de triângulos (limite da época; hoje em "Limites escolhidos") leva bem mais) não é interrompido: quem chama larga a espera, mas a thread só para no ponto seguinte, e a vaga fica ocupada até lá. Isso é a limitação que a documentação agora diz. Para cortar no meio seria preciso mexer no importador (outra etapa).

Os testes de cancelamento entre etapas usam ganchos de teste (`interno_para_testes::Ganchos`), que chamam um observador depois de cada etapa: `cancelamento.rs` prova que o cancelamento antes do GLB não monta o GLB, e que o cancelamento entre o GLB e o importador não chama o importador. Essas duas asserções são as que o mutante "sem ponto de consulta" quebra (ver "Verificação de que os testes pegam regressão").

## Achado 5: garantia de cancelamento (corrigido)

Antes, `garantia_o_cancelamento_para_a_thread_real_da_openskp` usava o fixture de 22 s com prazo de 300 ms e espera de 30 s. Não provava nada: sem cancelamento, a montagem terminaria em 22 s, dentro da espera. Agora usa uma **cadeia gerada** pelo escritor da OpenSKP (2^21 − 1 instâncias, profundidade 20, sem limite de instâncias), com prazo de 300 ms e espera de **2 s** pela thread. Sem o cancelamento, a montagem levaria vários segundos, e o teste falha. Roda na bateria padrão (a CI não tem fixtures).

Os testes com leitor injetado (`cancelamento.rs`) cobrem o caminho do progresso em três casos: prazo (`TempoEsgotado`), limite de instâncias (`LimiteDuranteLeitura`, com mínimo exato de 1.500 no leitor de teste) e sinal de cancelamento (`Cancelado`). Os três confirmam que a thread termina, por um `Drop` que liga a bandeira também durante o `resume_unwind`.

## Achado 6: vaga e memória soltas (corrigido, sem teste direto)

Em leitura abandonada, o resultado (até a cena inteira) e os bytes do arquivo (até 256 MB (limite da época; hoje em "Limites escolhidos")) saem da memória **antes** da vaga. Antes, a vaga era devolvida primeiro e os bytes só saíam no fim da closure, então uma leitura nova podia começar com a memória da anterior ainda ocupada. No caminho feliz a ordem continua a mesma (vaga antes da entrega, para quem recebe e já lê de novo não esbarrar na própria thread).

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

## Arquivos reais (25/12/2026, na nuvem)

Três arquivos reais, anônimos (sem nome de arquivo, ambiente ou pessoa). MB = 1024². O pico da importação completa é o do medidor da prova B0, que lê o arquivo uma vez a mais do que o programa: é um teto, não o valor exato do programa.

| arquivo | declara descomprimido | triângulos nas definições | leitura + conversão | importação completa | gravado no projeto (.skp + .glb) |
|---|---|---|---|---|---|
| 161 MB | 517 MB | 2,1 milhões | 20 s | pico 4,6 GB | 161 + 94 MB |
| 194 MB | 460 MB | 1,5 milhão | 16 s | pico 3,4 GB | 194 + 72 MB |
| 229 MB | 761 MB | 3,4 milhões | 24 s, pico 3,6 GB | pico 6,7 GB | 229 + 102 MB |

Os triângulos da tabela somam a frente e o verso guardados (o verso é um segundo desenho da mesma face, que a tela não desenha): ver "Peso do arquivo, salvar e reabrir".

O limite de arquivo sobe de 200 MB para 256 MB. Em 28/12/2026 subiu para 500 MB: ver "Limites escolhidos". Na época ele não subia sem o limite do `.axarq` (`arquivo::Limites::max_entrada`, 256 MB por recurso (limite da época; hoje em "Limites escolhidos")), porque o limite vale para a versão limpa gravada no projeto (o .skp não é guardado: só nome, tamanho e SHA-256): uma versão limpa acima de 256 MB seria recusada na confirmação. Manter o limite do .skp igual é uma escolha, até o pico de memória baixar. A coluna "gravado no projeto" da tabela é de antes do formato 27: hoje só o .glb é gravado. Os três arquivos reais cabem. O limite de bytes descomprimidos fica em 1 GB (limite da época; hoje em "Limites escolhidos"), só para VFF (ver a tabela de limites), e os três arquivos ficam abaixo dele. O pico de memória da importação completa continua alto (pendência 1). Em 28/12/2026 o item dentro do projeto (`max_entrada`) subiu de 256 MB para 512 MB: são dois limites separados, o do .skp (500 MB) e o do item (512 MB), e a versão limpa acima de 512 MB é recusada na importação com texto claro.

## Memória por etapa (26/12/2026, na nuvem, Linux, release)

Vivos é o que o programa ainda usa no fim da etapa; pico na etapa é o maior valor de vivos dentro dela; residente é o que o sistema entregou ao processo. MB = 1024².

Leitura (MB):

| Leitura | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Pico da varredura (pico vivo) | 2005 | 1739 | 3600 |
| OpenSKP terminou (vivos / residente) | 379 / 1573 | 392 / 1293 | 585 / 2729 |
| Conversão (pico vivo) | 687 | 643 | 987 |
| Medição das chapas (pico vivo) | 788 | 721 | 1236 |
| Resultado entregue (vivos / residente) | 557 / 1413 | 463 / 1100 | 778 / 2572 |

Importação (MB):

| Importação | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Preparada (pico vivo) | 2005 | 1739 | 3600 |
| Confirmada (vivos) | 2461 | 1532 | 3017 |
| Na vista (pico vivo / pico residente) | 3417 / 4610 | 2046 / 3057 | 4549 / 6531 |
| Importação solta (vivos / residente) | 1811 / 4019 | 1206 / 2579 | 2474 / 5698 |

O que os números dizem:

1. O pico da leitura é a varredura da OpenSKP. A conversão nossa fica entre 27% e 37% desse pico (cerca de um terço).
2. No fim da leitura do arquivo de 229 MB, 778 MB estão em uso e 2572 MB seguem com o processo: o alocador guarda os blocos livres para usar de novo. Desde 26/12/2026 a leitura pede a devolução (ver "Memória livre devolvida ao sistema").
3. O pico da importação é ao montar a vista, depois de confirmar, e não na leitura: o pico vivo de "na vista" é 4549, 3417 e 2046 MB (arquivos de 229, 161 e 194 MB), contra 3600, 2005 e 1739 MB em "preparada".

### Conversão que consome a cena da OpenSKP (26/12/2026)

A conversão passou a receber a cena da OpenSKP por valor: cada malha, nó e textura sai da memória logo depois de convertido, e `LeituraCena` não devolve mais a cena original. Memória viva na leitura, antes e depois (MB):

| Etapa da leitura | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Conversão (pico vivo) | 687 → 436 | 643 → 440 | 987 → 806 |
| Fim da conversão (vivos) | 687 → 424 | 643 → 408 | 987 → 611 |
| Medição das chapas (pico vivo) | 788 → 521 | 721 → 464 | 1236 → 854 |
| Resultado entregue (vivos) | 557 → 293 | 463 → 228 | 778 → 402 |

O que não mudou: o pico da leitura (é a varredura da OpenSKP, antes da conversão) e a memória viva em todas as etapas da importação pelo programa, que já soltava a cena original. A memória residente ficou praticamente igual: até 10 MB de diferença na leitura e até 116 MB, para mais e para menos, na importação. A cena, o `.glb` limpo e o laudo dos três arquivos saíram iguais aos de antes. As tabelas acima são de antes desta mudança.

Desligar as linhas soltas da OpenSKP (`include_curve_sets`) foi medido e descartado: economiza de 1 a 4 MB e tira um aviso útil.

Como repetir: os comandos estão no parágrafo "Medida de memória por etapa" do [README do `leitor_skp`](../crates/leitor_skp/README.md).

O que falta: medir no Windows com arquivo grande. A medida não inclui a placa de vídeo nem a janela.

### Memória livre devolvida ao sistema (26/12/2026)

Depois de ler, o programa já soltou o que usou, mas o alocador guarda os blocos livres para usar de novo, e o sistema continua contando essa memória para o programa. A leitura agora pede a devolução antes de entregar a cena (`leitor_skp::memoria_livre`), em cerca de 0,1 s no Linux. Residente (MB), antes (o maior de cinco rodadas) e depois (uma rodada):

| Momento | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Resultado da leitura entregue | 1411 → 349 | 1092 → 242 | 2575 → 422 |
| Pico do processo ao importar, salvar e reabrir | 4797 → 3815 | 3532 → 2758 | 6709 → 4434 |

O pico de bytes vivos não muda. Sem a devolução, a etapa seguinte pedia memória nova em cima da que estava parada. No Windows a chamada é outra (`HeapSetInformation` e `HeapCompact`) e o ganho ainda não foi medido.

### Importação sem cópias da cena (26/12/2026)

A memória de reimportação (que evita ler de novo o mesmo arquivo) guardava uma cópia inteira das cenas e do `.glb` limpo a cada confirmação. Agora ela aponta para os mesmos dados da importação e do projeto (`Arc`). Memória viva em uma rodada por arquivo (MB), antes e depois:

| Etapa | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Confirmada (vivos) | 2461 → 1328 | 1532 → 882 | 3017 → 1654 |
| Na vista (pico vivo) | 3417 → 2284 | 2046 → 1397 | 4549 → 3186 |
| Importação solta (vivos) | 1811 → 1507 | 1206 → 1009 | 2474 → 2120 |

O pico da leitura não muda (é o da OpenSKP). O `.glb` limpo e o laudo dos três arquivos saíram iguais aos de antes. Medido antes da devolução de memória livre da seção anterior, que não altera os bytes vivos.

### Uma peça por vez (26/12/2026)

A OpenSKP abre todas as peças (definições com geometria) ao mesmo tempo. Em arquivo de 32 MiB ou mais, a leitura agora abre uma, converte, guarda o resultado pequeno e fecha (módulo `duas_passadas`, só com a API pública da OpenSKP). Na dúvida, o arquivo é lido inteiro, como antes, e o motivo fica em `Relatorio::leitura_inteira`. Uma rodada (MB), antes (já com a devolução da memória livre) e depois:

| Medida | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Pico vivo da leitura | 2005 → 1039 | 1739 → 1109 | 3600 → 2318 |
| Pico residente em "preparada" | 2187 → 2178 | 1657 → 1506 | 3499 → 2602 |
| Pico residente em "na vista" | 3620 → 3549 | 2370 → 2366 | 4354 → 4313 |
| Tempo da leitura pela OpenSKP (s) | 18,5 → 21,9 | 14,2 → 19,2 | 32,6 → 31,0 |

1. Os três arquivos reais saem com a mesma `InstancedScene`, o mesmo `.glb` limpo e o mesmo laudo, sem cair na reserva.
2. A tabela foi medida antes de "Importação sem cópias da cena". Com as três mudanças juntas (memória livre, sem cópias, uma peça por vez), o pico residente do processo ao importar, salvar e reabrir passou de 4797 para 2415 MB (161 MB), de 3532 para 1733 MB (194 MB) e de 6709 para 2954 MB (229 MB). O pico continua na vista 3D: ler em lotes a peça grande, que faz o pico da leitura, só compensa depois de baixar a vista.
3. Os avisos do relatório passaram a sair em ordem alfabética e sem repetição, para não dependerem da ordem de leitura.
4. O ganho no Windows não foi medido.

### Uma cena só na memória (26/12/2026)

A importação guardava três cenas: a lida, a corrigida e a relida do `.glb` limpo. Agora a correção é feita na própria cena lida, e a corrigida só fica guardada quando há a pergunta dos pontos perdidos (B17), a única que a usa. Memória viva em uma rodada por arquivo (MB), depois da mudança anterior e desta:

| Etapa | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Confirmada (vivos) | 1328 → 957 | 882 → 655 | 1654 → 1195 |
| Na vista (pico vivo) | 2284 → 1913 | 1397 → 1169 | 3186 → 2727 |

### Os bytes do arquivo saem depois da leitura (26/12/2026)

O programa confere o tamanho antes de ler, lê o arquivo uma vez só (antes havia uma segunda cópia por um instante) e solta os bytes quando o modelo foi lido. A pergunta de escala (B06) e a troca de unidade releem do disco e conferem o SHA-256; se o arquivo sumiu ou mudou, a tela pede para importar de novo. Uma rodada por arquivo (MB):

| Etapa | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Confirmada (vivos) | 957 → 796 | 655 → 461 | 1195 → 966 |
| Na vista (pico vivo) | 1913 → 1752 | 1169 → 975 | 2727 → 2498 |

Somando tudo o que mudou em 26/12 (a conversão que consome a cena, a memória devolvida ao sistema, uma peça por vez e as três mudanças da importação), o pico residente do processo ao importar, salvar e reabrir foi de 4797 para 1824 MB (161 MB), de 3532 para 1135 MB (194 MB) e de 6709 para 2417 MB (229 MB). O `.glb` limpo e o laudo dos três arquivos continuam iguais aos do começo. As tabelas desta seção e da anterior foram medidas antes de juntar a leitura de uma peça por vez.

### Aviso antes de ler (26/12/2026)

O programa estima a memória pelo conteúdo descompactado declarado (4 vezes quando a leitura vai em peças, 5 em arquivo menor que 32 MiB, que é lido inteiro), compara com a memória livre e pergunta se a pessoa quer continuar quando falta. Um arquivo grande que não dá para ler em peças é lido inteiro e pode passar da estimativa, porque só se sabe disso durante a leitura. A medida do Windows não foi conferida.

### A malha uma vez só na vista (26/12/2026)

Cada decoração importada ficava duas vezes na memória: a malha no sistema dela, que a placa usa para repetir cópias iguais, e a malha na posição da obra. Com uma cópia só, a primeira não serve para nada e não é mais guardada. A malha também passou a ser montada triângulo a triângulo, sem uma lista de todos os triângulos soltos antes. Uma rodada por arquivo (MB), com a leitura de uma peça por vez dos dois lados:

| Etapa | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Na vista (vivos) | 1171 → 894 | 684 → 527 | 1670 → 1138 |
| Na vista (pico vivo) | 1752 → 1545 | 975 → 825 | 2498 → 1951 |

O pico residente do processo quase não muda (2417 → 2416 MB no de 229 MB): agora ele é o da leitura.

### Peso do arquivo, salvar e reabrir (26/12/2026)

Cinco rodadas por arquivo: memória é o maior valor, tempo é a mediana. MB = 1024².

| Do que é feito o arquivo | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Geometria (compactada / descompactada) | 122 / 476 MB | 86 / 350 MB | 159 / 689 MB |
| Texturas | 37 MB | 102 MB | 68 MB |
| Peças no arquivo (nenhuma sem uso) | 653 | 635 | 1745 |
| Faces guardadas / com as cópias | 1,02 / 2,02 milhões | 0,82 / 1,66 milhão | 1,52 / 3,34 milhões |
| Faces ocultas | 9,1% | 21,2% | 0,6% |

| Salvar e reabrir | 161 MB | 194 MB | 229 MB |
|---|---:|---:|---:|
| Salvar (pico vivo / tempo) | 2706 MB / 5,5 s | 2122 MB / 6,8 s | 3522 MB / 8,3 s |
| Reabrir (pico vivo / tempo) | 2102 MB / 7,3 s | 1457 MB / 4,8 s | 2874 MB / 11,7 s |
| Pico residente do processo, do início ao fim (antes da devolução da memória livre) | 4797 MB | 3532 MB | 6709 MB |
| `.glb` limpo hoje / com Deflate | 94 / 70 MB | 72 / 56 MB | 102 / 71 MB |
| Gravar o `.glb` hoje / com Deflate | 0,04 / 2,0 s | 0,03 / 1,6 s | 0,05 / 2,0 s |
| Ler o `.glb` hoje / com Deflate | 0,07 / 0,30 s | 0,06 / 0,23 s | 0,07 / 0,51 s |
| Triângulos na tela | 2.394.540 | 1.806.807 | 4.439.720 |

O que os números dizem:

1. A geometria descompactada é o maior peso da leitura; as texturas já vêm comprimidas.
2. O projeto reaberto tem as mesmas cenas e os mesmos triângulos, sem aviso, nos três arquivos.
3. O `.glb` limpo vai hoje sem compactar para o `.axarq` (`JA_COMPRIMIDAS`, no pacote `arquivo`). Com Deflate ele encolhe de 22% a 30%, ao custo de cerca de 2 s ao salvar. O programa não mudou: é só a medida.
4. Nenhum dos três chega ao teto de 8 milhões de triângulos do desenho. A conta de `triangulos_expandidos` (7.572.117 no de 229 MB) inclui o verso, que não vai para a tela.
5. A OpenSKP não leva imagem que não seja PNG nem JPEG: o arquivo de 194 MB tem 3 materiais que ficam sem textura por isso, e o de 161 MB tem 1. A leitura avisa.
6. A pilha usada na leitura ficou entre 32 e 44 KB, dos 64 MB reservados.

## Limites escolhidos e por quê

Todos em `crates/leitor_skp/src/opcoes.rs`.

| Limite | Valor | Por quê |
|---|---|---|
| Tamanho do arquivo | 500 MB (VFF); 256 MB (clássico) | Subiu de 256 MB em 28/12/2026 (plano dos 500 MB, aprovado em 26/12/2026): o maior real medido tem 229 MB. O clássico (até 2020) fica em 256 MB porque nenhum clássico grande foi medido. O item dentro do projeto é outro limite (linha própria nesta tabela). A partir de 32 MiB a leitura vai uma peça por vez: o pico de memória é a pendência 1. |
| Bytes descomprimidos (VFF) | 2 GB | Subiu de 1 GB em 28/12/2026: a razão máxima medida é 3,3, e um .skp de 500 MB declararia uns 1,66 GB. Barra a bomba de descompressão e vale só para VFF (SketchUp 2021 ou mais novo). O clássico (até 2020) não passa por esta conta, e nenhum clássico grande foi medido. Os três arquivos reais declaram de 460 MB a 761 MB, abaixo do limite. A bomba de referência de 1 GB agora passa, e a de 2 GB (2.147.495.046 bytes) é recusada. No limite, o pico de memória projetado é de uns 8 GB em peças (4 vezes o declarado) e 10 GB lido inteiro (5 vezes, abaixo de 32 MiB ou quando o arquivo cai na reserva (leitura inteira)), e ele cresce com o conteúdo descomprimido. |
| Tempo máximo | 30 s | Igual ao `leitor_dwg`. A maioria das leituras leva menos de 1 ms; o maior fixture converte em 0,6 s. |
| Triângulos (definições) | 10.000.000 | Subiu de 4.000.000 em 28/12/2026: o real de 229 MB tem 3,4 milhões contando o verso, e 500 MB dariam uns 7,4 milhões. A versão limpa que o programa grava e relê usa o mesmo número (`importador::cena::TRIANGULOS_DA_VERSAO_LIMPA`); arquivo recebido de fora continua em 4.000.000 (`Limites::default`). |
| Item dentro do projeto (maior `.glb` da versão limpa) | 512 MB | Subiu de 256 MB em 28/12/2026, por decisão do Felipe (card de 28/12/2026 11:40 UTC). O total do projeto (1 GB), o JSON (64 MB por entrada e 256 MB no total) e o iPad (64 MB) não mudaram. Um `.glb` acima de 512 MB é recusado na importação com texto claro. |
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

1. **Baixar o pico de memória** da importação completa: nos arquivos reais de 161 a 229 MB ele era de 3,4 a 6,7 GB e está entre 1,1 e 2,4 GB. Em 28/12/2026 os limites subiram: arquivo de 500 MB (clássico 256 MB), bytes descomprimidos de 2 GB e 10 milhões de triângulos. Falta medir o pico com um arquivo real entre 256 e 500 MB, e no Windows (só Linux foi medido). As medidas de 25 e 26/12 seguem valendo para 229 MB ("Arquivos reais" e "Memória por etapa").
2. **Validar o veio com arquivos reais** de chapa de madeira texturizada, na pasta `/mnt/project-files/leitor-skp/reais` (hoje vazia).
3. **Pilha** de 64 MB: medida em 26/12/2026 nos três arquivos reais, com uso de até 44 KB no fim da OpenSKP. Falta um arquivo com muitos níveis de grupo dentro de grupo.
4. **Cancelamento dentro do GLB e do importador:** não há ponto de consulta. Para cortar no meio, o importador precisa de um gancho (etapa 1, ou outra correção do importador).
5. **`triangulos_expandidos` sem limite** (etapa 1, quando o desenho expandir as instâncias).
6. **Formato desconhecido:** o relatório trata a versão ausente como VFF, sem terceiro estado.
7. **CI e `third_party`** (achado 12): decidir com o Opus como isolar o `third_party` do `fmt` e do `clippy` do workspace.
8. **Parecer jurídico** sobre a engenharia reversa antes de vender com o leitor ligado (ver `docs/leitor-skp-licencas.md`).

## Etapa 1: conversão direta (sem GLB)

`ler_como_cena` leva a `InstancedScene` direto para a `importador::Cena` (módulo `conversao`). O GLB ficou só em `ler_como_cena_pelo_glb`, para comparação. Os números são da bateria `tests/comparacao.rs` em release, nos 194 fixtures da OpenSKP (relatório completo em `relatorio-etapa1-fixtures.md`).

### Decisões, com os dados

| Assunto | Decisão | Dados |
|---|---|---|
| Verso | `Malha.triangulos` leva só a frente. O verso vai para `extras.skp.verso` (`{material, triangulos}` por primitiva). | Frente direta + verso da OpenSKP = total do GLB em 193 de 193. As chapas são as mesmas com ou sem verso: diferença máxima de 0,000 mm em 193 de 193. Incluir o verso dobraria os triângulos das faces coplanares, sem mudar a medição. |
| Veio com pintura herdada | Por triângulo, só nas primitivas herdadas (ver a linha seguinte). Triângulo herdado com o UV da projeção padrão da OpenSKP (U e V alinhados aos eixos da projeção, |cos| ≥ 0,9998, para a normal do próprio triângulo) sai sem `uvs`. UV diferente (posto pelo usuário, p. ex. face girada 90°) **fica**. Triângulo sem como comparar (área nula no espaço ou na UV) sai: na dúvida, sem veio. A malha leva `veio_nao_confiavel = true` quando algum triângulo herdado saiu. Caso residual aceito: face própria de **mesmo nome** com UV padrão perde o veio, porque a direção seria a mesma da herdada. Face própria de nome diferente nunca cai nessa regra. | Nos fixtures, 124 triângulos herdados saíram sem UV, em 9 arquivos (antes, 132 em 11: os 8 com UV do usuário ficaram). Nesses 9 arquivos nenhuma chapa tem veio no caminho direto. Chapas com veio: 193 de 193 iguais em quantidade, e nenhum par com direção diferente. **Os fixtures não exercitam a regra no veio**: a regra é coberta pelos testes com `.skp` gerado (`tests/gerados.rs`) e pelos unitários de `conversao.rs`. |
| Identificação do material herdado | Pela `variant_key` do recurso: a terceira parte, depois de `cor|`, traz o nome do material herdado seguido dos sufixos que a OpenSKP grava (`|alfa` se a transparência não é 1, `:colorized:N` se colorido, `:tex:...` se há textura). A primitiva é herdada quando o material dela casa com essa parte **inteira**, sufixo a sufixo (`herda`). Assim `Mad` não casa com o herdado `Mad:eira`. | Leitura de string de um campo público da OpenSKP (`resource_key`, `instanced_scene_build.rs`). Se o formato mudar, `faces_sem_material_numa_instancia_pintada_nao_tem_veio` quebra: ela exige `material_herdado = true` e chapa sem veio. Os unitários de `conversao.rs` montam a chave à mão, então não bastam sozinhos. |
| Identidade do UV | UV do GLB − UV do direto = UV herdado tirado + UV do verso texturizado. | Vale em todos os arquivos; nenhuma diferença negativa, e o verso texturizado sempre cabe no verso total da OpenSKP (checado no teste). |
| Ocultos e etiquetas ocultas | Entram na cena, marcados (`oculto`, `etiqueta_oculta`). Aviso agregado com a contagem. | 24 nós ocultos e 1 em etiqueta oculta nos fixtures. |
| Atributos dinâmicos | `InstancedNode::properties` é o dicionário `dynamic_attributes` já stringificado (`model.rs`, `internal/geometry.rs`). `dicionarios` leva os demais (`attribute_dictionaries`). | 6 nós com atributos nos fixtures. Coberto por `etiqueta_oculta_atributo_dinamico_e_oculto_chegam_aos_extras` (um `.skp` gerado). |
| Cor | `cor_base` vai em sRGB (revisto na etapa 2; na etapa 1 era linear). A OpenSKP guarda sRGB, e o GLB converte o fator linear para sRGB na leitura, então as duas fontes ficam na mesma escala. | Diferença com o GLB: para material com textura, o GLB põe fator branco e a textura leva a cor. O direto mantém a cor do material em `cor_base`, e `textura_cor_base` diz qual imagem desenhar. |
| Nome | `name_is_generated` já vem resolvido pela OpenSKP: quando é gerado, não há nome real da definição a usar. | Regra do briefing satisfeita sem código extra. |
| Unidades e eixos | Metros, Y para cima, igual ao caminho GLB. `mm_por_unidade = 1000`, `unidade_informada = true`. | Mesmas medidas que o GLB, em todas as chapas. |
| Dependência | Nenhuma dependência nova. O `importador` reexporta `Map` e `Value` (`serde_json`), que ele já usava. | Sem mudança em `Cargo.toml`. |

### Números (fixtures, release)

- Lidos como cena: direto 193, GLB 193, nos dois 193 de 194. O arquivo que falha nos dois (`b573eb91bb9f_vff_doubling_chain.skp`) dá "limite na leitura" (`LimiteDuranteLeitura`), que é a OpenSKP recusando a montagem, antes da conversão.
- Nós com malha iguais nos dois caminhos: 193 de 193.
- Chapas em mesmo número e medidas iguais: 193 de 193.
- Tempo de conversão somado (193 arquivos, rodada desta etapa, release): direto 362,5 ms, GLB 772,3 ms.
- Nos extras, somando os 193: 24 nós ocultos, 1 em etiqueta oculta, 6 com atributos dinâmicos. A contagem de malhas com veio não confiável (29 na rodada anterior) não foi refeita depois das correções.

### Fixture que mudou

O relatório da etapa 0 citava `6107d5e68ee7_vff_doubling_chain.skp` (7,2 KB, "limite de saída"). Esse arquivo não está mais em `/tmp/openskp-fixtures`. O atual `b573eb91bb9f_vff_doubling_chain.skp` tem o mesmo tamanho e dá "limite na leitura" nos dois caminhos, que é a leitura da OpenSKP (código que esta etapa não mexe). A categoria mudou porque o arquivo mudou, mas isso não foi verificado byte a byte.

### Pendências

1. ~~A montagem (`montar`, que mede as chapas) não tem ponto de consulta~~ **Resolvida na etapa 2**: a medição consulta o cancelamento em cada nó (ver "Etapa 2").
2. `triangulos_expandidos` ainda sem limite (etapa 2, quando o desenho expandir as instâncias).
3. `gerador` diz `SketchUp (versão X)`, como o briefing pede. O README proíbe marcas nos textos ao usuário: se o gerador aparecer na tela, é preciso trocar. Hoje é só metadado.
4. Arquivos reais: tamanho, tempo e memória foram medidos em três arquivos reais em 25/12/2026 (seção "Arquivos reais"), fora da pasta do repositório; falta validar o veio.
5. ~~**Verso pintado com a frente sem pintura**~~ **Resolvida na etapa 2** (ver "Etapa 2").
6. ~~**Cancelamento dentro de `montar`**~~ **Resolvida na etapa 2** (ver "Etapa 2").
7. **Visibilidade de faces** (etapa 2, se a tela precisar): `extras.skp.visivel` vale para nós. Faces ocultas no nível da face não entram, porque a OpenSKP não as entrega por padrão. Uma face numa etiqueta oculta dentro de um grupo visível entra sem marca.
8. **Veio que o GLB perde** (não mexido, é a referência): com a instância pintada e as laterais herdadas com UV, o caminho GLB não dá veio na chapa com faces próprias giradas. O direto dá (`faces_proprias_giradas_com_o_nome_do_herdado_dao_veio_na_largura`). A causa é o UV herdado das laterais, que embaralha a direção no GLB. Sem pintura na instância, e sem material de verso, os dois dão o mesmo veio (`faces_proprias_giradas_sem_pintura_da_instancia_dao_o_mesmo_veio_que_o_glb`).

### Correções da revisão da etapa 1

Decisões tomadas nas correções (Opus, revisão alta):

- **Veio herdado por triângulo** (acima). Triângulo degenerado sai, por cautela.
- **Visibilidade efetiva** (`extras.skp.visivel`): calculada na pré-ordem. Os campos próprios (`oculto`, `etiqueta_oculta`) ficam como estão.
- **Matriz de nó com NaN ou infinito** vira identidade, com aviso agregado (antes, o arquivo inteiro era recusado pelo `montar`). A matriz global que estoura ainda é recusada pelo `montar`.
- **Malha ou material referenciado e ausente**: aviso agregado (antes, sumia em silêncio).
- **`herda` por sufixo**, com a chave de material com textura no formato real (`:tex:`).
- **Versão do cabeçalho** (`gerador`): só dígitos e pontos, até 64 caracteres; o resto vira `None`.
- **Cor**: `cor_base` era linear, como o glTF (revogado na etapa 2: agora é sRGB, ver "Etapa 2"). Com textura, `cor_base` não é multiplicador da imagem.
- **Unidades**: páginas em polegadas e Z para cima; `limites` em metros e Y para cima; `posicao_mm` nos eixos do SketchUp (Z para cima).
- **Teste da comparação com as três igualdades afirmadas** (nós com malha, frente + verso = GLB, chapas ±0,1 mm) nos pares Ok/Ok. Hoje 193 de 193 nas três.


## Etapa 2: importação, cor, verso, cancelamento e app

Cada item do briefing, com a decisão e o número medido. Os testes e os comandos da etapa 2 estão no relatório da etapa 2, que fica fora do repositório (pasta de projeto compartilhada, não versionada).

### Itens 1 e 2: medição e cor (importador)

- **Cache de medição.** A chave é o índice da malha, o mm por unidade (bits) e a matriz 3×3 linear (bits). Um nó que repete a malha com a mesma matriz reaproveita a medição, deslocada pelo centro.
- **Medição de 20.000 nós** (2.000 chapas únicas de 948 triângulos, sintético, `crates/importador/tests/medicao_grande.rs`, `#[ignore]`): antes 58,14 s; depois 5,96 s (5,77 s na primeira repetição). Pico de memória de 294 MB para 301 MB, incluindo cerca de 270 MB da cena sintética.
- **Orçamento de triângulos medidos.** Estourar `max_triangulos_medidos` não é erro: a cena traz `medicao_incompleta` (`nos_sem_medir`, `limite`). O orçamento conta os triângulos medidos de fato, os índices de corpos que cada nó recebe (cópias do cache inclusive) e um custo fixo de 32 unidades por corpo (`CUSTO_POR_CORPO`, correção N1 da segunda revisão). Cópia de corpo único não gasta, pois não guarda corpos (correção B1). O custo mínimo da malha confere antes da transformação e da separação (M1).
  - Sonda da revisão (release, `/tmp/rev2-sonda`, reexecutada depois da correção): 24.200 nós de corpo único: sucesso em 5,61 s, `medicao_incompleta` None, pico de 291 MB. Na main, o mesmo caso dá `ERRO`.
  - 400 peças soltas (4.800 triângulos) em 5.000 nós: para em 0,28 s com 835 nós sem medir, 19.992.000 índices guardados, pico de 504 MB. Em 20.000 nós: para em 0,28 s com 15.835 sem medir, pico de 516 MB. Antes da correção, o mesmo caso de 20.000 nós chegava a 2.401 MB. (Números medidos antes do custo fixo por corpo; com ele, o orçamento para antes em corpos.)
  - A tela de importação mostra o aviso (`Importacao::avisos`, "Modelo grande: …"). Ao reabrir um projeto não há aviso (pendência).
- **Cor em sRGB (decisão revista).** `cor_base` vai em sRGB nos dois formatos. A OpenSKP guarda sRGB (byte / 255). O glTF guarda o fator linear, e o importador o converte para sRGB na leitura. Assim um cinza que é 128 em sRGB sai 128 no .skp e no glTF, no editor, na vista e no importador. Isto revoga a decisão da etapa 1 ("linear, como o glTF"). Testes atualizados: `gltf_montado.rs` (verdes em sRGB) e `gltf_exemplo.rs` (240/255).

### Item 3: verso pintado com frente sem pintura (I4)

- Um triângulo de frente sem material cujo gêmeo de verso está pintado leva o material e o UV do verso, com o aviso "N triângulo(s) de face invertida pintados só no verso: usado o material do verso.". Os gêmeos se acham pelas posições dos vértices quantizadas em 1 µm. Pintura na frente nunca é trocada pela do verso.
- Marcador `unpainted_back` por primitiva em `extras.skp.verso`.
- Fixtures (diagnóstico `crates/leitor_skp/tests/verso_pintado.rs`, com `LEITOR_SKP_VERSO_SAIDA`): 2.595 triângulos no arquivo coedge e 42 no capilla, total de 2.637, o mesmo número da revisão.
- **Desvio do briefing:** o aviso conta **triângulos**, não faces.

### Item 4: cancelamento e progresso ponta a ponta (leitor_skp)

- `ler_como_cena_acompanhado` e `ler_arquivo_como_cena_acompanhado` levam um `Acompanhamento` (cancelamento e progresso) do arquivo até a montagem da cena. O cancelamento é conferido antes da leitura, na espera do chamador, no progresso da OpenSKP e em cada nó da medição (`montar_acompanhado`).
- Modelo gerado, release: quem chama volta 6,2 ms depois do sinal; a thread para 155 ms depois.
- **Correção I1:** o prazo (`tempo_maximo`) e `opcoes.cancelamento` também param a montagem. A thread confere um único sinal, que a espera liga com as três causas (`Acompanhamento::com_sinal`). A tela de importação não tem prazo para o .skp (`ler_com_prazo(..., Duration::MAX)`), porque a pessoa pode cancelar; reabrir projeto mantém o prazo de 30 s.
- `Erro::Cancelado` vira `ErroImportacao::Cancelado` ("Importação cancelada.").

### Item 5: editor

- `editor::leitura_de_modelo::ler(formato, bytes, recursos, opcoes, acomp)`: o .skp vai para o `leitor_skp`, o resto para `ler_bytes_acompanhado`. Os três pontos que liam (preparar, reabrir projeto, reler com outra unidade) passam por ela.
- Feature `skp` do editor, ligada por padrão: `leitor_skp` opcional; `openskp` só como dev-dependency. `cargo build -p editor --no-default-features` compila. Sem a feature, um .skp dá "Este programa foi compilado sem o leitor de .skp.".
- `Sessao::pedido_de_importacao()` devolve um `PedidoDeImportacao` (`Send`), e `PedidoDeImportacao::preparar(self, bytes, nome, recursos, acomp)` roda fora da sessão. `preparar_importacao` continua como atalho. Uma verificação de compilação garante `Send` para `Importacao` e `PedidoDeImportacao`.
- Testes em `crates/editor/tests/leitura_de_modelo.rs`, incluindo um .skp gerado pela OpenSKP que é salvo e reaberto como decoração.
- **Não testado:** reler um .skp com outra unidade (`definir_unidade`) não tem teste próprio.
- **Correção I2 (app):** o tique passa a decidir por `LeituraEmCurso::passo`, que devolve um `Evento` (progresso, abrir a tela ou mensagem). Depois do Cancelar, um modelo que chega é descartado e a barra diz "Importação cancelada.". Uma segunda importação é recusada com mensagem (`recusa_de_nova_importacao`). Testes sem janela em `importacao_fundo::testes_de_estado`.

### Item 6: app

- A leitura e a medição rodam na thread `importacao-3d`. A janela recebe o progresso e o resultado por um `slint::Timer` (100 ms) e um canal `std::sync::mpsc`.
- Painel "Importando <nome>… <etapa> <porcentagem>", com barra e botão Cancelar. O item Importar fica desligado durante a leitura. Cancelar, trocar de projeto e fechar a janela pedem a parada.
- O filtro "Modelos 3D" inclui `skp` com a feature `skp` do app (`default = ["skp"]`, `skp = ["editor/skp"]`).
- Sobre: "CAD de móveis sob medida." (sem a frase da etapa 1) e a linha de crédito da OpenSKP, com licença MIT, só com a feature. A frase de engenharia reversa **não está no programa** (a afirmação anterior era falsa). O item jurídico segue pendente de parecer; ver `docs/leitor-skp-licencas.md`.
- **Não verificado:** a tela não foi vista em execução (sem captura de tela nesta etapa). A lógica tem testes em `crates/app/src/importacao_fundo.rs`.
- **Correção I3 (instalador):** o instalador existe (`crates/instalador`). A OpenSKP entrou em `CREDITOS` (licença MIT, no fim da lista). O `LICENSE` vai na pasta do programa como `LICENSE-OpenSKP.txt` (passo 2 do README do instalador); desde a segunda revisão o empacotador recusa a pasta sem ele. O rodapé da aba Créditos foi trocado por uma frase verdadeira. Não há seção "Licenças de terceiros" na tela Sobre.
- **Não verificado:** o pacote real não foi gerado nem instalado nesta etapa (sem Windows). Não foi feita captura de tela da tela Sobre nem da aba Créditos.

### Correções da revisão da etapa 2

- **B1, M1:** o orçamento inclui os índices dos corpos de cada nó (cópias inclusive), e o custo mínimo da malha confere antes do trabalho caro. Teste: `copias_de_malha_com_muitos_corpos_gastam_orcamento_e_param_com_corpos_contados` (400 corpos em 5.000 nós) e `orcamento_confere_o_custo_minimo_antes_de_separar`.
- **B2:** o aviso "Modelo grande: N peças não foram analisadas para virar chapa (limite de M triângulos)." vem primeiro na lista de `Importacao::avisos` (com "1 peça não foi analisada" no singular). Testes em `editor/src/importacao.rs`.
- **I1:** veja o item 4 e o item 5 acima.
- **I2:** veja o item 6 acima.
- **I3:** veja o item 6 acima.
- **I4:** esta seção e as de licenças e do leitor corrigidas; a frase de engenharia reversa e a falta de instalador deixaram de ser afirmações.
- **M3, M4, M5, M6:** ver as decisões no código e no README da feature (cores e verso).

### Correções da segunda revisão (N1 a N5)

- **N1 (orçamento e corpos pequenos):** cada corpo guardado custa 32 unidades além dos seus índices (`CUSTO_POR_CORPO` em `medir.rs`). Uma unidade vale cerca de 8 bytes (um índice), então o padrão de 20 milhões fica perto de 160 MB de saída no pior caso (estimativa). Caso do parecer (200 triângulos soltos, um corpo cada, em 100 mil nós com a mesma rotação): antes, 19.999.800 corpos e cerca de 4,5 GB; agora a medição para com `medicao_incompleta`, com no máximo 606.060 corpos guardados. O pico do processo de teste em release é de 192 MB (os 100 mil nós entram nessa conta). Testes: `triangulos_soltos_em_muitos_nos_param_com_corpos_limitados` (novo) e `copias_de_malha_com_muitos_corpos_gastam_orcamento_e_param_com_corpos_contados` (renomeado; antes o nome prometia memória, e o teste só conferia índices). Os testes de orçamento exato de dois corpos passaram a 111 (para parar) e 112 (para medir). Mutação: com `CUSTO_POR_CORPO = 0`, o teste novo falha (19.999.800 corpos). O resultado sem estouro não mudou: `medir_uma_vez_por_malha_da_o_mesmo_que_medir_cada_no` continua igual.
- **N2 (créditos na tela):** a caixa da aba Créditos (`instalador.slint`) passa a 318 px (52 px do cabeçalho e 7 linhas de 38 px) e a lista fica num `ScrollView`, que rola se a lista crescer. A captura `03-licenca-creditos` mostra os sete itens, incluindo serde_json e OpenSKP, e a caixa do aceite fica acima da linha do rodapé.
- **N3 (LICENSE no pacote):** o empacotador (`empacotar.rs`) recusa a pasta do componente `programa` sem `LICENSE-OpenSKP.txt`, com erro `PacoteInvalido`. Não foi a leitura do pacote que mudou: pacotes antigos continuam abrindo. Testes: `pasta_do_programa_sem_licenca_openskp_nao_vira_pacote`, `pasta_do_programa_com_licenca_openskp_leva_o_arquivo_no_pacote` e `componente_que_nao_e_o_programa_nao_precisa_da_licenca`. O README (passo 2) diz isso. O rodapé "vem na pasta do programa" passa a ser verdadeiro para todo pacote gerado pelo empacotador.
- **N4 (captura):** o teste de capturas usa `TEXTO_RODAPE_CREDITOS`, o mesmo rodapé do programa.
- **N5 (textos e nomes):** a doc de `Contexto::acomp` (leitor_skp) descreve o sinal interno (`com_sinal`); o teste `creditos_tem_os_seis_do_desenho` virou `creditos_tem_os_sete_do_desenho`.

### Pendências que continuam

- Mostrar na interface o aviso de `medicao_incompleta` ao reabrir projeto (hoje só na importação).
- **M2:** granularidade do cancelamento e do progresso. Não há consulta dentro de `separar_corpos` nem de `medir` numa malha enorme, nem nas leituras de glTF, OBJ, Collada e 3DS. "Lendo o .skp" fica sem fração, embora a OpenSKP relate progresso a cada 500 instâncias.
- **M7:** reabrir projeto com decoração .skp roda na thread da interface, com prazo de 30 s por recurso. Um .skp grande congela a abertura e, se passar do prazo, a decoração fica "ilegível".
- **M8:** o teste de salvar e abrir o .skp não grava nem lê um `.axarq` de verdade. Os .skp de 2021 em diante já são zip e não estão em `JA_COMPRIMIDAS`, então são recomprimidos à toa.
- **M9 (resolvido em 26/12/2026):** eram três cópias do arquivo inteiro na memória. Agora é uma só, e ela sai depois da leitura (ver "Os bytes do arquivo saem depois da leitura").
- **N6 (registrar):** a vaga do leitor volta cerca de 145 ms depois do prazo ou do cancelamento (a thread desmonta o modelo antes de soltar a vaga). Uma leitura de .skp que começa nesse intervalo recebe "Uma leitura anterior de .skp ainda está terminando…". Só acontece se a pessoa cancelar e importar outro .skp no mesmo instante (`crates/leitor_skp/src/lib.rs`, perto de 455-470).
- **N7 (registrar):** o teste `prazo_no_meio_da_leitura_libera_a_vaga_e_a_leitura_seguinte_funciona` (`leitor_skp/tests/acompanhamento.rs`) passa com e sem a correção de prazo, porque o prazo de 300 ms cai na leitura da OpenSKP. A montagem é provada pelo teste de `opcoes.cancelamento`. Falta um teste de prazo que caia na montagem.
- **Licenças sem texto no pacote:** Apache-2.0 (Cycles, Open Image Denoise), MIT (serde_json) e as outras da lista de créditos não têm texto empacotado. O rodapé só fala da OpenSKP. Item próprio.
- Tela Sobre com seção "Licenças de terceiros" (texto da licença), se for o caminho escolhido em vez do arquivo no pacote.
- Item jurídico: frase de engenharia reversa do .skp, pendente de parecer jurídico. Não foi acrescentada ao programa.
- Gerador `SketchUp (versão X)` nos textos (etapa 1, item 3).
- Visibilidade no nível da face (etapa 1, item 7).
- Arquivos reais: tamanho, tempo e memória foram medidos em três arquivos reais em 25/12/2026 (seção "Arquivos reais"), fora da pasta do repositório; falta validar o veio.
- Decisão de CI sobre o `third_party/openskp` (achado 12).

## Cópias de dentro do modelo desenhadas por instância (PR 3b, parte 2)

Um modelo importado repete peças (puxadores, cadeiras). Cada nó do arquivo que usa a mesma malha e só muda de lugar ou de giro é uma cópia rígida: a placa de vídeo guarda os triângulos uma vez e recebe só a posição de cada cópia. A malha da cena não muda, porque corte, medida e seleção leem nela.

Como a cópia é achada: `CenaVista::montar` junta os nós por malha e pela forma da matriz (MᵀM, que não muda com giro) e prova que a transformação é rígida. Antes de usar, `LayoutDeMalhas` confere canto por canto (folga de 0,01 mm), cor, aparência e UV. Ficam no caminho direto: espelhadas e em escala diferente da base, vidro, textura sem UV própria, grupo que poupa menos de 2.000 triângulos e decoração repetida no projeto (essa já é instanciada inteira).

| Arquivo | Triângulos na vista | Guardados na placa | Redução | Grupos | Cópias |
|---|---:|---:|---:|---:|---:|
| real-1 | 4.439.720 | 3.244.325 | 27% | 30 | 247 |
| real-2 | 1.806.807 | 1.282.165 | 29% | 13 | 55 |
| real-3 | 2.394.540 | 2.177.897 | 9% | 22 | 86 |

Achar e conferir custou de 23 a 91 ms por montagem da lista (Linux, release). A memória do processo não muda; o ganho é na da placa.

Limites conhecidos: no Raio X as faces se somam na ordem de desenho, e a cor de faces sobrepostas pode mudar um pouco; duas faces no mesmo lugar, de nós diferentes, podem piscar se só uma for instanciada.

## O que está fora da câmera não vai para a placa (PR 3c)

Em todos os modos, a caixa de cada objeto e a de cada cópia é testada contra o campo de visão antes do desenho. Sombra, spot e espelho usam o volume deles, então a peça fora da tela que faz sombra dentro dela continua valendo. Câmera no centro do modelo, a 1,60 m do piso, 45 graus de abertura vertical, média de 8 direções:

| Arquivo | Triângulos na vista | Desenhados, em média | Redução |
|---|---:|---:|---:|
| real-1 | 4.439.720 | 3.223.528 | 27% |
| real-2 | 1.806.807 | 1.214.696 | 33% |
| real-3 | 2.394.540 | 2.153.696 | 10% |

Escolher o que desenhar levou menos de 1 ms. Limite conhecido: as partes não repetidas de um modelo importado formam um objeto só e vão inteiras quando qualquer pedaço dele aparece.

## Arquivo grande gerado (28/12/2026)

Arquivo **gerado** pelo `gerar_skp_grande` (`crates/editor/tests/limite_do_skp.rs`), sintético e não real. Formato VFF (SketchUp 2021 ou mais novo): 400 definições, 1.100.000 faces quadradas com altura pseudoaleatória, 800 instâncias em até 30 m, 200 texturas PNG de ruído de 512 x 512 usadas por algumas faces, semente fixa, coordenadas em polegadas.

| Medida | Valor | Como |
|---|---|---|
| Tamanho do arquivo | 287.673.686 bytes (274,3 MB) | gerador, release |
| Bytes declarados no ZIP | 836.543.122 bytes (797,8 MB) | gerador |
| Triângulos nas definições | 4.400.000 (4 por face: 2 de frente e 2 de verso). A cena guarda só a frente, 2.200.000; a vista mostra 4.400.000 porque cada definição é colocada duas vezes | gerador; diagnóstico temporário (apagado); medidor |
| `memoria_estimada` do arquivo | 3.346.172.488 (`Some`) | gerador |
| Tempo de gerar | 38,4 s (release); pico do processo do gerador 5.904 MB | gerador |
| `.glb` da versão limpa | 295,461 MB cru (309.812.972 bytes); 200,042 MB compactado (67,7% do cru) | medidor |
| Reabrir | cenas 1 antes e 1 depois; triângulos 4.400.000 antes e 4.400.000 depois; avisos 0 | medidor |
| Importação completa | passou, com o item de 512 MB; uma rodada, release, Linux | medidor |
| Pico residente | 3.214 MB (na etapa reaberta); maior pico numa etapa: 3.821 MB (na vista) | medidor |
| Duração total até reabrir | 64,1 s | medidor |

Duração por etapa (mediana de uma rodada, release):

| Etapa | Segundos |
|---|---:|
| preparada | 41,8 |
| prévia | 2,1 |
| decidida | 2,2 |
| confirmada | 0,3 |
| na vista | 7,8 |
| importação solta | 0,1 |
| salva | 1,7 |
| reaberta | 8,1 |

Compactação do `.glb` (medidor): gravar 202,2 ms, compactado 4.111,1 ms; ler 280,9 ms, compactado 411,5 ms; resultado idêntico. Desenho: 4.400.000 triângulos na vista, com teto de 8.000.000; nenhum objeto fora do desenho.

O gerador clássico (até 2020) foi recusado pelo limite de 256 MB, como deve ser: medido em 28/12/2026 com o `create` antigo, de 405.957.734 bytes, com `ArquivoGrande` e limite de 268.435.456 bytes.

Pendência: o pico residente de 3,2 GB e os 64 s para o arquivo de 275 MB foram medidos numa rodada, só no Linux. Falta medir no Windows e com mais rodadas (pendência 1).

Segunda medida, com o mesmo gerador e mais geometria (`AXIORDOS_SKP_FACES=2100000`, `AXIORDOS_SKP_TEXTURAS=60`; uma rodada, release, Linux): arquivo de 292.326.497 bytes (278,8 MB), 1.286,6 MB declarados, 8.400.000 triângulos nas definições (4.200.000 de frente) e `.glb` de 243,5 MB. Entrou, salvou e reabriu com 8.400.000 triângulos na vista antes e depois (duas cópias de cada definição) e avisos 0. Pico residente de 5.210 MB (na vista); preparada em 83,8 s e reaberta em 15,7 s. É a prova de um .skp com mais de 4 milhões de triângulos de frente e de um projeto acima do teto de desenho: a vista mostrou 7.990.500 triângulos e deixou 409.500 fora, sem tirar nenhum objeto inteiro.

Projeto de 4.100.000 triângulos (`projeto_com_4_100_000_triangulos_salva_e_reabre_sem_aviso`, um nó por 100 mil triângulos; não é o arquivo gerado):

| Medida | Debug | Release |
|---|---|---|
| Tempo do teste | 79 s a 90 s | 14,5 s |
| Pico (RSS do processo do teste) | 2.907 MB | 2.890 MB |
| Etapas (debug): `escrever_glb` 14,9 s; salvar 11 s; abrir e reabrir 48,4 s | | |
