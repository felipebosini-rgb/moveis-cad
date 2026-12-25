# Piloto simulado: ensaio no Windows (etapa A1)

**O que prova** (no runner `windows-latest`): os instaladores 0.1.0 e 0.1.1 instalam, atualizam,
reparam e desinstalam nos dois escopos (todos os usuários e só para mim); o programa abre um
projeto, salva pela janela nativa de salvar e fecha; a pasta de instalação e o registro somem na
desinstalação e a configuração do usuário fica; nenhuma DLL do Visual C++ é exigida.

**Como rodar:** na aba Actions, workflow "Piloto simulado (ensaio Windows)", botão "Run workflow".
Ele também roda sozinho em PR que muda o próprio workflow, `.cargo/`, `Cargo.lock`, `scripts/piloto/`, `crates/instalador/`
ou a abertura do programa (`main.rs`, `abertura_gpu.rs`, `centralizacao_janela.rs` e `filtro_da_janela.rs`, em `crates/app/src/`). A saída vem no artefato
`piloto-saida` (capturas PNG, `resultado-todos.json`, `resultado-mim.json`, `dlls.txt`; e, do
processo do usuário comum, `mim-processo-saida.txt`, `mim-processo-erro.txt` e, se ele não chegou
a começar, `mim-erro-inicial.txt`).
Os testes do arquivo (`cargo test -p arquivo`) rodam depois do ensaio, sempre; uma falha neles
não impede a saída de ser guardada.
Rodar aqui no Linux: não roda; os scripts são só para o Windows.

**Arquivos:** `dlls.ps1` (dependências via dumpbin), `ensaio.ps1 -Escopo todos|mim` (o escopo mim
cria o usuário comum `João Marceneiro`, com senha aleatória que nunca é impressa, e o apaga no fim).

**`janela.ps1 -Exe <caminho> [-Nome janela] [-Escala 125]`** (contrato JAN-1, Windows PowerShell 5.1 e
pwsh 7): põe a tela em 1920×1080 e a escala pedida (pela API não documentada do DisplayConfig; se
ela não pegar, confere o DPI da janela e usa a variável `SLINT_SCALE_FACTOR`), abre o programa com o
perfil normal do usuário e confere que ele abre maximizado e ocupando a área útil do monitor (cada borda
a até 24 px dela). Depois restaura a janela (tem de sair da maximização e começar dentro da tela),
maximiza de novo, fecha pelo `CloseMainWindow` (com `Stop-Process` só no processo que abriu se não
fechar em 15 s) e devolve a escala e a resolução anteriores. Grava `piloto-saida\<Nome>.json` e as
capturas `<Nome>-aberta.png`, `<Nome>-restaurada.png` e `<Nome>-de-novo.png` na raiz do repositório, e
sai com 1 se alguma conferência reprovar. Não roda no Linux nem em máquina sem Windows; não cobre placa
de vídeo, o instalador nem o usuário comum. No workflow, a janela é medida em 100%, 125% e 150%, sempre
em 1920×1080.

**O que não cobre:** placa de vídeo real (o runner usa a CPU, `SLINT_WGPU_CPU=1`, quando o
programa não abre pela GPU); Windows 10/11 de casa (o runner é Windows Server, com Visual Studio
e runtimes); SmartScreen; telas onde o mínimo de 1280×620 lógicos não cabe (1366×768 a 125%, 1080p
a 175%), que seguem sem cobertura; região e acento real do cliente;
clique do usuário no programa (só a janela de salvar é guiada por teclas); impressora; a CNC.
Os dois pacotes levam o mesmo `axiordos-arq.exe`: o teste prova a instalação e a atualização,
não uma diferença de comportamento entre as versões.

**Como ler o resultado:** cada conferência vira uma linha na tabela do resumo do job. `nao_coberto`
significa que a janela não abriu como o usuário comum e não é aprovação; `registro` é só registro.
