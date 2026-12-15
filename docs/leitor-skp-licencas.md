# Licenças e riscos do leitor de .skp

Documento da etapa 0 do leitor de .skp. Diz de onde vem o código de terceiros, sob qual licença, e o que ainda depende de parecer. Não é parecer jurídico.

## 1. OpenSKP (código de terceiros)

- **O que é:** biblioteca em Rust puro para ler arquivos .skp (formato de modelos 3D de um programa de modelagem), versão **1.8.0**.
- **Autor e licença:** Ahsan Mehmood, **MIT** (copyright 2024-2026). O texto da licença está em `third_party/openskp/LICENSE`, copiado sem alteração.
- **Origem:** repositório público da OpenSKP, pasta `packages/rust`, commit `d80d57c94099056543f1e5f727a8cd3ea5ee7f31`. Registro completo em `third_party/openskp/VENDORED.md`.
- **Como entrou:** cópia **fixa** em `third_party/openskp`. Só `src/` e `LICENSE`; `tests/`, fixtures, `examples/` e `viewer/` ficaram de fora. O `Cargo.toml` foi reescrito (sem `publish`, com os testes internos desligados porque dependem das fixtures que não foram copiadas). O `src/` **não é editado**; correção nossa vai no pacote `crates/leitor_skp`, ou, se for inevitável, entra como patch registrado em `VENDORED.md`.
- **Dependências:** nenhuma (a OpenSKP não traz crates externos).
- **Uso de APIs internas da OpenSKP:** três funções de `openskp::internal::vff` (módulo `#[doc(hidden)]`) são usadas pelo pacote. Ficam registradas em `docs/leitor-skp-achados.md` (achado 9), que é o lugar a conferir ao subir a versão, porque a regra desta etapa proíbe editar `third_party/openskp/VENDORED.md`.
- **Quando sobe de versão:** é decisão. Recopiar, atualizar `VENDORED.md` e rodar a bateria de `crates/leitor_skp`.

## 2. Engenharia reversa por terceiro

A OpenSKP é **engenharia reversa do formato .skp feita por terceiro**, sem afiliação com o fabricante do formato. Isso tem três consequências:

1. **A licença MIT do código da OpenSKP não cobre o formato.** O formato é do fabricante do programa de modelagem. Ler arquivos de um formato proprietário por engenharia reversa é uma área com risco jurídico que depende do país, do uso e das leis de propriedade intelectual e de interoperabilidade. A MIT da OpenSKP só dá permissão sobre o código dela.
2. **Antes de vender o programa com o leitor de .skp ligado, é preciso parecer jurídico.** Isso vale mesmo que o leitor fique desligado por padrão, se a chave de recurso for ligada para clientes pagantes. O parecer deve dizer se o uso é aceitável no nosso caso, e o que o comunicado de produto pode ou não dizer.
3. **O texto do produto não usa marcas de terceiros.** As mensagens ao usuário dizem "arquivo .skp" e "programa de modelagem onde ele foi feito", sem logotipo, selo nem nome de produto. A mesma regra vale para a documentação visível ao usuário (ver `crates/leitor_dwg/README.md`, seção "Marca").

Na tela Sobre (etapa 2), o programa deve creditar a OpenSKP (MIT, Ahsan Mehmood) e registrar que o leitor de .skp é uma leitura por engenharia reversa feita por terceiro. Esse crédito **fica para a etapa 2**, junto da tela Sobre.

## 3. Arquivos de teste

- **Gerados pelo próprio escritor da OpenSKP** (`openskp::create`): os arquivos da bateria padrão são criados em memória durante o teste. Não há arquivo de terceiro no repositório.
- **Bomba de descompressão e cadeias de componentes:** também montadas em memória nos testes (`tests/descompressao.rs` com `write_zip` da OpenSKP e tamanhos reescritos; `tests/comum/mod.rs::gerar_cadeia`). O arquivo `bomba_1gb.skp` usado nas medições é só de sonda, fora do repositório, e não entra nele.
- **Fixtures da OpenSKP** (194 arquivos, 13 MB): ficam **fora do repositório**, em `/tmp/openskp-fixtures`, e a bateria só os lê quando `OPENSKP_FIXTURES` aponta para eles. Os relatórios não copiam o conteúdo deles, só nomes, números e categorias de erro. A licença desses arquivos não foi verificada nesta etapa; antes de qualquer distribuição deles, conferir.
- **Arquivos reais** (de clientes ou de usuários): **nunca entram no repositório**. Ficam só na pasta indicada por `LEITOR_SKP_REAIS` (hoje `/mnt/project-files/leitor-skp/reais`, vazia). O `.gitignore` da raiz barra `*.skp` e a pasta `crates/leitor_skp/reais/`. Os relatórios de arquivos reais são anônimos (`real-001`...).

## 4. Dependências novas

Nenhuma. O pacote usa a OpenSKP (MIT) e o `importador` que já está no workspace. `proptest` já era dependência de desenvolvimento do workspace. Não há crate novo no `Cargo.lock` além dos dois pacotes locais (`leitor_skp` e `openskp`).

## 5. Pendências jurídicas

- [ ] Parecer sobre a engenharia reversa do formato .skp, antes de vender com o leitor ligado.
- [ ] Verificar a licença dos fixtures da OpenSKP, se algum dia forem distribuídos.
- [x] Crédito da OpenSKP no instalador (lista de créditos, licença MIT) e o `LICENSE` na pasta do programa como `LICENSE-OpenSKP.txt` (correção da revisão da etapa 2; passo 2 do README do instalador). A linha de crédito também aparece na tela Sobre, só com a feature `skp`.
- [ ] Frase de engenharia reversa na tela Sobre: **não existe no programa**. Se for acrescentada, depende de revisão jurídica antes. Este item fica em aberto até o parecer.

## Arquivos de teste da SketchUp/testup-2 (Trimble, MIT)

`crates/leitor_skp/tests/corpus/testup-2/`: 8 arquivos `.skp` salvos pelo próprio SketchUp (uma era de formato por arquivo), copiados de `SketchUp/testup-2` no commit `8d9c2acdb0d4a46f5e2cddc60a2fc4a0f67a09bd`. Licença MIT, © 2014-2024 Trimble Inc., em `LICENSE` na mesma pasta, com o `README.md` de origem. O SketchCraft (MIT, Jason Sutter) é a fonte de onde vieram os arquivos; não está afiliado à Trimble. Usados por `tests/corpus_testup2.rs`.
