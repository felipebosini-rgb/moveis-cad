# Conferência de gravação de DWG (AutoCAD 2020)

> **Primeira versão. Não foi testada num AutoCAD de verdade.** Por isso o primeiro passo de teste é o passo 4.

## Para que serve

O script abre cada desenho da prova (DWG) e o DXF da mesma amostra no AutoCAD 2020 que está no seu computador, sem janela, e confere se o DWG abriu certo: camadas, layouts, entidades por layout e tipo, total de entidades, blocos, extensão e o AUDIT. Ele **não altera os seus desenhos**: trabalha sempre numa cópia, que é apagada no fim.

No fim você recebe um veredito por arquivo e, para cada versão de DWG, se ela passou ou não.

## Passo a passo

1. Extraia o zip em `C:\prova-dwg`. Confira que o `conferir-dwg.ps1`, o `manifesto.csv`, o `conferir-modelo.scr` e a pasta `desenhos` estão **direto** dentro de `C:\prova-dwg`, sem uma pasta a mais no meio.
2. Abra o PowerShell na pasta: clique na barra de endereço do Explorador de Arquivos (onde aparece o caminho da pasta), digite `powershell` e aperte Enter. Abre uma janela azul já na pasta certa.
3. Cole na janela azul e aperte Enter. **Faça isto toda vez que abrir a janela azul.** Vale só para aquela janela:
   ```
   Set-ExecutionPolicy -Scope Process Bypass -Force
   ```
   Se o Windows ainda reclamar, clique com o botão direito no `conferir-dwg.ps1`, vá em Propriedades e marque "Desbloquear".
4. **Teste primeiro.** Cole e aperte Enter:
   ```
   .\conferir-dwg.ps1 -Teste -SemPausa
   ```
   Isso usa só uma amostra (o DWG 2018 e o DXF dela) e mostra na tela o roteiro e o que o AutoCAD respondeu.

   **O teste certo** mostra:
   - a primeira linha do resumo: `MODO TESTE: uma amostra so. NAO vale como aprovacao.`;
   - a situação `TESTE OK`;
   - duas linhas com `->`: uma com `REFERENCIA` (o DXF) e uma com `APROVADO` (o DWG).

   **Qualquer outra coisa, pare** e mande o `resultado.zip` na conversa do projeto. Se aparecer erro na tela, copie o texto e mande também.
5. Se o teste deu certo, rode tudo:
   ```
   .\conferir-dwg.ps1 -SemPausa
   ```
6. Abra **no AutoCAD normal** o arquivo `desenhos\prancha-2018.dwg`. **Não salve nada.** Olhe os layouts, as janelas, as cotas e os acentos, e anote se apareceu alguma janela pedindo recuperação. Anote também qualquer aviso que o AutoCAD mostrar.
7. Devolva o arquivo `resultado.zip` (fica dentro de `C:\prova-dwg`) na conversa do projeto, junto com as suas anotações do passo 6.

## Opções que você pode precisar

Coloque depois do nome do script, separadas por espaço:

| Opção | Para que serve |
|---|---|
| `-Teste` | só uma amostra (DWG 2018 e o DXF dela), mostrando o roteiro e o log |
| `-AutoCAD "caminho\accoreconsole.exe"` | se o AutoCAD estiver em outro lugar |
| `-TimeoutSegundos 300` | tempo máximo por arquivo (padrão: 180) |
| `-SemPausa` | não pede Enter no final |

O script precisa estar na mesma pasta do `manifesto.csv`, da pasta `desenhos` e do `conferir-modelo.scr`.

## O que sai

Dentro da pasta `C:\prova-dwg\resultado`:

- `resumo.txt`: o veredito por versão de DWG. **Esta é a resposta principal.** No teste, a primeira linha avisa que não vale como aprovação.
- `resumo.csv`: uma linha por arquivo, com o veredito, os motivos, o número de erros do AUDIT e uma observação (abre no Excel).
- `fatos`: o que o AutoCAD registrou de cada arquivo.
- `logs`: o que o AutoCAD respondeu em cada arquivo.
- `audit`: o relatório `.adt` do AUDIT de cada arquivo.

O `resultado.zip` tem a pasta `resultado` inteira, sem os desenhos.

## Veredito

- **APROVADO**: o DWG abriu com o próprio nome, terminou, o AUDIT deu 0 erros, o cabeçalho do arquivo é o da versão, o total de entidades bate com a soma por layout, e ele é igual ao DXF da mesma amostra.
- **REPROVADO**: vale qualquer um destes motivos, e a tela mostra a linha que causou:
  - o DWG não abriu, ou abriu outro desenho;
  - não chegou ao fim (sem a linha `fim`, ou passou do tempo);
  - o log mostra recuperação, desenho inválido ou erro de abertura;
  - o AUDIT deu erro ou não tem linha de total;
  - o cabeçalho do arquivo não é o da versão (AC1015 para 2000, AC1024 para 2010, AC1027 para 2013, AC1032 para 2018);
  - o total de entidades não bate com a soma, ou não há nenhuma entidade em Model;
  - camadas, layouts, entidades por layout e tipo, blocos ou extensão são diferentes do DXF da mesma amostra (tolerância de 0,001).
- **SEM BASE**: o DXF da mesma amostra não abriu ou não passou nas verificações do próprio arquivo, então não dá para comparar.
- **REFERENCIA**: é o DXF; serve só de base. Não é aprovado nem reprovado.

Uma versão só é **APROVADA** se todos os DWG dela forem APROVADO.

Estes avisos vão só para a coluna `observacao` e **não reprovam**: "não foi salvo por aplicativo Autodesk"; no DXF, nome aberto diferente ou AUDIT com erro.

## Se algo der errado

- Apareceu "Nao consegui apagar o resultado anterior", ou "a pasta resultado\trabalho esta presa": feche o Excel, os arquivos da pasta `resultado` e, se for `resultado\trabalho`, o AutoCAD. Depois rode de novo.
- Apareceu aviso sobre o `resumo.csv`: feche o Excel. O script tenta de novo sozinho.
- O zip não foi gerado: compacte a pasta `resultado` à mão (botão direito, Enviar para, Pasta compactada) e devolva esse zip.
- Se o AutoCAD passar a criar arquivos `.adt`, digite `AUDITCTL` no AutoCAD e responda `0`. O script avisa no fim quando houve tempo esgotado ou arquivo sem fim.

## Quanto tempo demora

Cada arquivo abre o AutoCAD de novo, então conte alguns segundos a alguns minutos por arquivo. Deixe o computador ligado e não feche a janela. Se a janela for fechada no meio, rode de novo.
