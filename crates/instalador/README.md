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
   opcionais (acervo de materiais, objetos 3D e modelos extras, Cycles, atalho na área de trabalho,
   abrir arquivos do Axiordos Arq) e o espaço livre da pasta que vale agora. Trocar o escopo ou a
   pasta mede o espaço de novo. Os objetos 3D vêm marcados e os modelos extras desmarcados; a linha
   dos extras explica que o crédito do autor aparece no programa.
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

   Compile de dentro do repositório e sem a variável `RUSTFLAGS`. No alvo `x86_64-pc-windows-msvc`, o
   `.cargo/config.toml` da raiz embute o runtime do Visual C++ no `.exe`. Sem ele, o programa e o
   instalador pedem a `VCRUNTIME140.dll`, que não vem com o Windows, e não abrem num computador limpo.

2. Preparar uma pasta só com os arquivos do programa. O empacotador leva **tudo** que estiver
   dentro da pasta, então não aponte para `target\release` inteiro (ali há arquivos de build que
   não fazem parte do programa). Crie uma pasta vazia e copie para ela o `axiordos-arq.exe` e os
   outros arquivos que o programa precisar (se houver). O `axiordos-arq.exe` é obrigatório.
   **Licença da OpenSKP (leitura de .skp, MIT):** copie também `third_party\openskp\LICENSE` para a
   pasta com o nome `LICENSE-OpenSKP.txt`. É ele que leva o aviso de copyright e o texto da licença
   junto com o programa (a MIT exige isso nas cópias). Sem o arquivo, o empacotador recusa a pasta
   e não gera o pacote.
   **Licença do SketchCraft (vista 2D do corte 3D, MIT):** copie também
   `third_party\sketchcraft-core\LICENSE` para a pasta com o nome `LICENSE-SketchCraft.txt`. Vale o
   mesmo: sem o arquivo, a pasta do programa é recusada.
   **Avisos das bibliotecas de terceiros (LICENCAS-DE-TERCEIROS.txt, obrigatório):** gere o arquivo na
   pasta com `python scripts\licencas\gerar.py --saida <pasta>\LICENCAS-DE-TERCEIROS.txt`. O script
   roda o cargo-about 0.9.3 (`cargo install --locked cargo-about@0.9.3 --features cli`) e leva uns dois
   minutos. Sem o arquivo, a pasta do programa é recusada.
   **Instalador de teste com a leitura do Revit:** o instalador de venda sai sem ela, e o empacotador
   recusa um programa compilado com a chave `rvt`. Para um instalador de teste, compile com
   `cargo build --release --locked -p app --features rvt`, copie também
   `crates\leitor_rvt\licencas\LICENSE-rvt.txt` e `NOTICE-rvt.txt`, gere os avisos com
   `gerar.py --com-leitor-de-revit` e passe `--instalador-de-teste revit` ao empacotador. O nome do arquivo
   de saída tem de conter `teste-revit`.

3. Gerar o pacote (use caminhos absolutos):

   ```bat
   cargo run --release -p instalador --bin empacotar -- --programa C:\dist\programa --versao 1.2.3 --saida C:\dist\pacote.zip
   ```

   Opções: `--programa <pasta>` (obrigatória), `--acervo <pasta>` (componente opcional com
   materiais, céus e objetos 3D, instalado em `acervo/` ao lado do programa), `--objetos <pasta>`
   (componente opcional `acervo-objetos`, instalado em `acervo-objetos/`), `--extra <pasta>`
   (componente opcional `acervo-extra`, instalado em `acervo-extra/`), `--cycles <pasta>`
   (componente opcional, só se existir), `--versao <X>` (obrigatória), `--saida <arquivo>`
   (obrigatória) e `--anexar-em <executavel_base>` (opcional).

   As pastas de biblioteca (`--objetos` e `--extra`) são as montadas pelo
   `scripts/acervo/baixar_pacote.py --pacote objetos|extra --destino <pasta>`, com o `acervo.json`,
   o `release.json`, o `LEIA-ME.md` e a pasta `LICENCAS/` ao lado de `objetos/`. O empacotador
   confere a pasta contra o `acervo.json`: falta de um arquivo que ele lista é erro, tamanho ou
   sha256 diferente é erro, e arquivo fora do manifesto é erro (salvo `acervo.json`, `release.json`,
   `LEIA-ME.md` e o que está em `LICENCAS/`). O extra exige
   `LICENCAS/CC-BY-4.0.txt` (o crédito é obrigatório). Quem não tem os pacotes monta o pacote só
   com o programa, como antes. O empacotador grava e relê o ZIP em
   partes (streaming com buffer de 256 KiB) e confere com a mesma validação do instalador.

4. **Pacotes grandes (recomendado com o acervo completo, >500 MiB) — ZIP anexado como overlay:**
   Embutir um ZIP de ~600 MiB com `include_bytes!` pode estourar o limite do linker PE/COFF no
   Windows. Para evitar isso, compile primeiro o executável base do instalador **sem** definir
   `AXARQ_PACOTE_INSTALADOR`:

   ```bat
   cargo build --release -p instalador
   ```

   Em seguida, gere o instalador único anexando o pacote ZIP ao final do executável base em
   streaming (`--anexar-em`):

   ```bat
   cargo run --release -p instalador --bin empacotar -- --programa C:\dist\programa --acervo C:\dist\acervo --versao 1.2.3 --anexar-em target\release\axiordos-arq-instalador.exe --saida C:\dist\axiordos-arq-instalador.exe
   ```

   Ao abrir sem `--pacote`, o instalador tenta primeiro ler o ZIP anexado ao final do próprio
   executável (`Pacote::abrir_embutido`) e só faz fallback para o pacote embutido pelo `build.rs`
   quando não há overlay. Para o instalador final, a assinatura digital do `.exe` deve ser feita
   depois deste passo.

5. **Pacotes pequenos (desenvolvimento/teste) — embutimento via `build.rs`:**
   Alternativamente, para pacotes pequenos, aponte `AXARQ_PACOTE_INSTALADOR` para o caminho
   absoluto do `pacote.zip` antes de compilar:

   ```bat
   set AXARQ_PACOTE_INSTALADOR=C:\dist\pacote.zip
   cargo build --release -p instalador
   ```

   No PowerShell: `$env:AXARQ_PACOTE_INSTALADOR = "C:\dist\pacote.zip"`. No toolchain MinGW
   (`x86_64-pc-windows-gnu`) o `build.rs` precisa de `windres`.

Sem a variável e sem ZIP anexado como overlay, o `build.rs` embute um ZIP vazio: é o "instalador de
desenvolvimento", que funciona com `--pacote <zip>`.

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
  são opcionais: `acervo` (materiais, céus e objetos antigos, em `acervo/`), `acervo-objetos`
  (objetos 3D, em `acervo-objetos/`), `acervo-extra` (modelos extras CC BY 4.0, em `acervo-extra/`)
  e `cycles`. O formato não ganhou campo novo: um pacote sem eles é um pacote normal.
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
axiordos-arq-instalador instalar --pasta <dir> [--todos] [--com-acervo | --sem-acervo] [--com-objetos | --sem-objetos] [--com-extra | --sem-extra] [--com-cycles] [--todos-usuarios] [--atalho-area] [--sem-axarq] [--pacote <zip>]
axiordos-arq-instalador reparar [--pasta <dir>] [--pacote <zip>]
axiordos-arq-instalador atualizar [--pasta <dir>] [--todos] [--com-acervo | --sem-acervo] [--com-objetos | --sem-objetos] [--com-extra | --sem-extra] [--com-cycles] [--pacote <zip>]
axiordos-arq-instalador desinstalar [--pasta <dir>] [--apagar-config]
axiordos-arq-instalador info [--pacote <zip>]
```

Os subcomandos (`instalar`, `reparar`, `atualizar`, `desinstalar`, `info`) rodam sem janela e
imprimem o resultado no terminal. `--acao` e a janela sem argumentos abrem a janela.

- `--todos` inclui todos os componentes opcionais (como `acervo`, `acervo-objetos`, `acervo-extra` e
  `cycles`), salvo os que têm `--sem-`.
- Em `instalar`, os objetos 3D (`--com-objetos` / `--sem-objetos`) entram por padrão quando o pacote
  os traz. O extra (`--com-extra` / `--sem-extra`) só entra com `--com-extra` ou `--todos`. Dar
  `--com-` e `--sem-` para o mesmo componente é erro de uso.
- Em `atualizar`, `--com-objetos`, `--com-extra` e `--com-cycles` adicionam só esse componente, e
  `--sem-objetos` e `--sem-extra` o removem (o motor não tem `--sem-cycles`: ele só sai desinstalando).
  Os outros instalados ficam.
- Em `instalar`, se o pacote contiver o componente `acervo`, ele é incluído por padrão (alinhado à
  tela da interface), a menos que `--sem-acervo` seja passado; `--com-acervo` é aceito como alias
  explícito/idempotente.
- Em `atualizar`, os componentes já instalados são mantidos; `--com-acervo` adiciona apenas o
  acervo (sem puxar `cycles`) e `--sem-acervo` omite/remove o acervo.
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
