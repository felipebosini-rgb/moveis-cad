# Gerar DWG de referência no AutoCAD 2020

> **Primeira versão. Não foi testada num AutoCAD de verdade.** Por isso o primeiro passo é rodar com `-Teste`.

## Para que serve

O programa precisa ser testado com arquivos .dwg de várias versões. Este script pega os seus arquivos .dxf e, usando o AutoCAD 2020 que já está no seu computador (Windows), grava cada um como DWG nas versões **2000, 2004, 2007, 2010, 2013 e 2018**. Cada DWG fica com o mesmo nome do DXF, formando um par para comparar.

Ele não mexe nos seus DXF originais: só lê e faz uma cópia.

## Passo a passo

1. Abra no Explorador de Arquivos a pasta onde estão estes arquivos (`gerar-dwg-referencia.ps1` e `regravar-modelo.scr`; os dois precisam ficar juntos).
2. Confira onde estão os seus DXF. O script espera `C:\Projetos\CAD-Consultoria\testes\dxf`. Se for outra pasta, use `-Entrada` (veja abaixo).
3. **Teste primeiro.** Clique na barra de endereço do Explorador de Arquivos (onde aparece o caminho da pasta), digite `powershell` e aperte Enter. Abre uma janela azul já na pasta certa. Cole e aperte Enter:
   ```
   .\gerar-dwg-referencia.ps1 -Teste -SemPausa
   ```
   Isso usa só o primeiro arquivo, só a versão 2018, e mostra na tela o que o AutoCAD respondeu. (Depois do teste, rodar com o botão direito em "Executar com o PowerShell" também funciona e faz a versão completa.)
4. No fim aparece um **RESUMO**. Se disser "Com sucesso: 1", o teste deu certo. Procure na Área de Trabalho a pasta `dwg-referencia\2018` e veja se o .dwg está lá.
5. Se o teste falhar, tire foto ou copie o texto que apareceu na tela e mande na conversa do projeto (inclusive os trechos "script .scr gerado" e "log do accoreconsole").
6. Se o teste deu certo, rode tudo:
   ```
   .\gerar-dwg-referencia.ps1 -SemPausa
   ```

## Se o Windows bloquear

Se aparecer uma mensagem dizendo que a execução de scripts está desabilitada, cole isto na mesma janela azul e depois rode o script de novo:

```
Set-ExecutionPolicy -Scope Process Bypass
```

Isso vale só para aquela janela; quando você fechar, volta ao normal. Se o arquivo veio da internet e o Windows reclamar, clique com o botão direito no arquivo, vá em Propriedades e marque "Desbloquear".

## Opções que você pode precisar

Coloque depois do nome do script, separadas por espaço:

| Opção | Para que serve |
|---|---|
| `-Teste` | só o primeiro arquivo e só a versão 2018, mostrando o log |
| `-Entrada "D:\minha pasta"` | pasta com os DXF (não entra em subpastas) |
| `-Saida "D:\resultado"` | onde gravar (use uma pasta sem acentos) |
| `-AutoCAD "caminho\accoreconsole.exe"` | se o AutoCAD estiver em outro lugar |
| `-TimeoutSegundos 300` | tempo máximo por arquivo (padrão: 120) |
| `-Retomar` | continua de onde parou, pulando o que já foi gerado (só vale arquivo com a assinatura certa e mais de 1 KB) |
| `-IdiomaIngles` | acrescenta `/l en-US` na chamada do AutoCAD; deixe desligado, a não ser que o `-Teste` mostre comandos não reconhecidos |
| `-SemPausa` | não pede Enter no final |

## Quanto tempo demora

São 82 arquivos x 6 versões = **492 gravações**. Cada uma abre o AutoCAD de novo, então conte algo como **de 1 a 3 horas** (pode ser mais num computador lento). Deixe o computador ligado e não feche a janela. Se interromper, rode de novo com `-Retomar`. Cada gravação que passar de 120 segundos é cancelada e marcada como falha, e o script segue para a próxima.

## O que sai

Na Área de Trabalho, pasta `dwg-referencia`:

- `2000`, `2004`, `2007`, `2010`, `2013`, `2018`: os DWG gerados (`2018\nome.dwg`)
- `dxf`: cópia dos DXF originais, com o mesmo nome (`dxf\nome.dxf`)
- `log-geracao.csv`: uma linha por arquivo e versão, com OK ou FALHA (abre no Excel)
- `logs`: o que o AutoCAD respondeu em cada gravação

Um DWG só conta como sucesso se o AutoCAD terminou com código de saída 0, o arquivo existe, tem **mais de 1 KB**, os 6 primeiros bytes são o código certo da versão (AC1015, AC1018, AC1021, AC1024, AC1027, AC1032) **e** o log do AutoCAD não diz que o DXF deixou de abrir (essa conferência do log ainda não foi testada num AutoCAD de verdade). Quando passa do tempo ou falha, o DWG parcial é **apagado**, para o `-Retomar` nunca aceitar um arquivo cortado.

## Para onde mandar o resultado

1. Clique com o botão direito na pasta `dwg-referencia` e escolha "Enviar para" e "Pasta compactada (zip)".
2. Envie o .zip na conversa do projeto.

Atenção: se os desenhos forem de clientes, envie só se você tiver permissão. Arquivos reais de clientes nunca vão para o repositório do código.

## Detalhes técnicos (pode pular)

- `regravar-modelo.scr` é o roteiro do AutoCAD: desliga janelas (`FILEDIA 0`), grava com `_.SAVEAS` na versão pedida, devolve `FILEDIA 1` (a variável fica gravada no registro) e sai com `_.QUIT` descartando alterações. O script troca `{FORMATO}` e `{SAIDA}`, apaga linhas em branco e comentários (no .scr, linha em branco vale como Enter) e grava o roteiro temporário em ANSI, terminando com quebra de linha.
- O AutoCAD é chamado assim: `accoreconsole.exe /i "arquivo.dxf" /s "roteiro.scr"` (com `/l en-US` no fim só se você usar `-IdiomaIngles`). O log dele costuma sair em UTF-16 e o script o lê assim. Se `-Entrada` for a própria pasta `<Saida>\dxf`, a cópia do DXF é pulada.
- Feito para o Windows PowerShell 5.1 (o que já vem no Windows 10 e 11); a página de código ANSI do roteiro é escolhida de forma explícita, então o PowerShell 7 também serve. Nenhum dos dois foi testado num AutoCAD de verdade.
