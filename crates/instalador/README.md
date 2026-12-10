# Instalador do Axiordos Arq (núcleo)

O crate `instalador` é o instalador do Windows: o pacote do programa, a transação (instalar,
atualizar, reparar e desinstalar), o diário que desfaz o que ficou pela metade, o acesso ao
Windows atrás de um trait e a janela (Slint, renderização por software). Ele tem dois binários:

- `axiordos-arq-instalador`: o instalador. Sem argumentos (ou só com `--pacote`), abre a janela;
  com subcomandos, roda sem janela (ver "Linha de comando").
- `empacotar`: gera o pacote do programa (um ZIP com `manifesto.json`) a partir da pasta do
  build.

## Telas

A janela segue as telas do `Fluxo` (`src/fluxo.rs`), desenhadas em `ui/instalador.slint`:

1. Boas-vindas (requisitos: Windows 64 bits, placa, espaço livre).
2. Licença (abas Contrato e Créditos; só avança com o aceite).
3. Local: escopo (só para mim, HKCU; ou todos os usuários, HKLM), pasta, componentes
   opcionais (Cycles, atalho na área de trabalho, abrir arquivos do Axiordos Arq) e o espaço livre
   da pasta que vale agora. Trocar o escopo ou a pasta mede o espaço de novo.
4. Andamento (com cancelamento; a transação volta quando cancelada ou com falha).
5. Fim (concluído, com a opção de abrir o programa) ou Erro (com os detalhes para copiar).

Quando já há uma instalação, a janela abre na manutenção (Reparar, Atualizar, Desinstalar),
com a confirmação antes de desinstalar.

## Manifesto embutido (Windows)

`windows/instalador.manifest` é embutido no `.exe` pelo `build.rs`:

- `asInvoker` (sem `uiAccess`): o instalador não pede UAC pelo nome; a elevação é pedida só
  quando uma operação precisa (HKLM ou pasta protegida).
- DPI `PerMonitorV2`, Common Controls v6, `longPathAware`, código de página UTF-8 e
  `supportedOS` do Windows 10/11.

Com o toolchain `msvc`, o `build.rs` passa `/MANIFEST:EMBED` e `/MANIFESTINPUT` ao linker. Com
`gnu` (MinGW), compila um `.rc` com `windres` e liga o `.o` resultante. Se o `windres` não existir
ou falhar, sai um aviso de build e o `.exe` fica sem o manifesto (sem `asInvoker`).
Para conferir no `.exe` gnu: `grep -c asInvoker target/x86_64-pc-windows-gnu/release/axiordos-arq-instalador.exe`.

## Gerar o instalador final no Windows

O `axiordos-arq-instalador` embute o pacote do programa dentro do próprio `.exe`. Por isso a
ordem importa: primeiro o pacote, depois o instalador.

1. Gerar o programa em modo de lançamento:

   ```bat
   cargo build --release -p app
   ```

   O binário sai em `target\release\axiordos-arq.exe`.

2. Preparar uma pasta só com os arquivos do programa. O empacotador leva **tudo** que estiver
   dentro da pasta, então não aponte para `target\release` inteiro (ali há arquivos de build que
   não fazem parte do programa). Crie uma pasta vazia e copie para ela o `axiordos-arq.exe` e os
   outros arquivos que o programa precisar (se houver). O `axiordos-arq.exe` é obrigatório.
   **Licença da OpenSKP (leitura de .skp, MIT):** copie também `third_party\openskp\LICENSE` para a
   pasta com o nome `LICENSE-OpenSKP.txt`. É ele que leva o aviso de copyright e o texto da licença
   junto com o programa (a MIT exige isso nas cópias). Sem o arquivo, o empacotador recusa a pasta
   e não gera o pacote.

3. Gerar o pacote (use caminhos absolutos):

   ```bat
   cargo run --release -p instalador --bin empacotar -- --programa C:\dist\programa --versao 1.2.3 --saida C:\dist\pacote.zip
   ```

   Opções: `--programa <pasta>` (obrigatória), `--cycles <pasta>` (componente opcional, só se
   existir), `--versao <X>` (obrigatória) e `--saida <pacote.zip>` (obrigatória). O empacotador
   relê o ZIP que acabou de gerar e confere com a mesma validação do instalador.

4. Apontar a variável para o pacote, com caminho absoluto. O `build.rs` lê o caminho na hora de
   compilar.

   ```bat
   set AXARQ_PACOTE_INSTALADOR=C:\dist\pacote.zip
   ```

   No PowerShell: `$env:AXARQ_PACOTE_INSTALADOR = "C:\dist\pacote.zip"`.

5. Compilar o instalador (o manifesto é embutido automaticamente):

   ```bat
   cargo build --release -p instalador
   ```

   O resultado é `target\release\axiordos-arq-instalador.exe`, com o pacote e o manifesto
   embutidos. Para o instalador final, a assinatura digital do `.exe` deve ser feita depois deste
   passo. No toolchain MinGW (`x86_64-pc-windows-gnu`) o `build.rs` precisa de `windres`.

Sem a variável, o `build.rs` embute um ZIP vazio: é o "instalador de desenvolvimento". Ele só
funciona com `--pacote <zip>`.

Para conferir um pacote sem instalar nada:

```bat
axiordos-arq-instalador info --pacote C:\dist\pacote.zip
```

## Formato do pacote

Um ZIP com `manifesto.json` na raiz e os arquivos dos componentes. O manifesto tem:

```json
{
  "formato": 1,
  "produto": "Axiordos Arq",
  "versao": "1.2.3",
  "componentes": [
    {
      "id": "programa",
      "obrigatorio": true,
      "arquivos": [
        { "caminho": "axiordos-arq.exe", "tamanho": 12345, "sha256": "<hex minúsculo>" }
      ]
    }
  ]
}
```

- `formato` é `1`; `produto` é `Axiordos Arq`.
- O componente `programa` é obrigatório e precisa ter `axiordos-arq.exe`. Outros componentes
  (como `cycles`) são opcionais.
- Cada arquivo tem o caminho relativo à pasta do componente, o tamanho em bytes e o SHA-256.
  O instalador confere os três antes de instalar.
- Limites: 1 MiB para o manifesto, 2 000 arquivos e 4 GiB no total.
- O pacote não pode ter caminhos com `..`, nomes reservados pelo Windows (como `CON` ou `NUL`)
  nem os nomes que o instalador usa para si mesmo (`.instalador-*` e `instalacao.json`).

## Linha de comando

```text
axiordos-arq-instalador                                  (abre a janela)
axiordos-arq-instalador --pacote <zip>                   (abre a janela com o pacote dado)
axiordos-arq-instalador --acao <reparar|desinstalar> [--pasta <dir>]   (abre a janela)
axiordos-arq-instalador instalar --pasta <dir> [--todos] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
axiordos-arq-instalador reparar [--pasta <dir>] [--pacote <zip>]
axiordos-arq-instalador atualizar [--pasta <dir>] [--todos] [--pacote <zip>]
axiordos-arq-instalador desinstalar [--pasta <dir>] [--apagar-config]
axiordos-arq-instalador info [--pacote <zip>]
```

Os subcomandos (`instalar`, `reparar`, `atualizar`, `desinstalar`, `info`) rodam sem janela e
imprimem o resultado no terminal. `--acao` e a janela sem argumentos abrem a janela.

- `--todos` inclui os componentes opcionais.
- `--todos-usuarios` escolhe o escopo de todos os usuários (registro em HKLM). Sem ele, a
  instalação é só para o usuário atual (HKCU).
- `--acao` é a forma que o Windows grava em "Programas e Recursos" (`UninstallString` e
  `ModifyPath`). Sem `--pasta`, reparar, atualizar e desinstalar usam a pasta do próprio
  executável, desde que ela tenha o `instalacao.json`.
- Código de saída: o processo que lança a cópia temporária (desinstalação sem elevação) sai com
  0 logo depois de lançar a cópia. Esse 0 significa "cópia lançada", não "desinstalação
  concluída". Automação (winget, scripts) que rode o `UninstallString` não deve confiar nele; deve
  conferir o resultado pelo registro de eventos ou pela ausência da instalação.

## Testes

No Linux (o instalador só compila ali para testes; o acesso ao Windows usa a implementação em
memória):

```bash
cargo test -p instalador
cargo clippy -p instalador --all-targets -- -D warnings
cargo clippy -p instalador --target x86_64-pc-windows-gnu --all-targets -- -D warnings
```

Os testes de `sistema_windows` (registro, associação, atalhos e COM) só rodam no Windows.

## Pacote sem o leitor de .skp

`cargo build --workspace --no-default-features` **não** desliga o leitor de .skp: o `render-cena`
depende do `editor` com os padrões (`crates/render-cena/Cargo.toml`), e a feature `skp` volta a ligar
no app. Para um programa sem o leitor, compile o app sozinho: `cargo build -p app --no-default-features`.
Sem a feature, o filtro de arquivos não traz `.skp` e um .skp aberto dá o erro de programa sem o leitor.
Esta é a pendência de unificação de features registrada na doc (`docs/leitor-skp-achados.md`).
