# Grupos no modelo livre

Como o clique e as ferramentas do modelo livre tratam os grupos. O código da regra está em `crates/modelo_livre/src/grupos.rs` (o que é grupo e o que há nele), `crates/editor/src/escolha.rs` (`RegraDeGrupo`, o alvo do clique) e `crates/editor/src/sessao/grupos_livres.rs` (abrir, fechar, agrupar e desagrupar).

## O que é um grupo

- **Grupo do usuário:** o que o Agrupar cria. No núcleo, é um grupo com pelo menos um grupo filho; cada filho é uma peça. Só ele muda o clique.
- **Grupo de peça:** o que o programa cria sozinho para manter separadas duas peças encostadas. Clica-se nele como numa peça solta.
- Em arquivo de fora com grupo dentro de grupo, vale o de cima, e abri-lo libera todos os níveis.
- Um grupo do usuário que perde a última peça filha se desfaz no mesmo passo, e o que sobrou nele fica solto.

## Clique

- **Grupo fechado:** um clique em qualquer peça escolhe o grupo inteiro (`AlvoRef::Grupo`). Ctrl soma, Shift alterna, Ctrl + Shift tira. O duplo clique abre.
- **Grupo aberto:** escolhe-se só o que está dentro, com as regras da peça solta. Com Selecionar e sem Ctrl nem Shift, clicar fora ou no vazio sai dele (na tampa do corte, não); o botão "Fechar o grupo" também. O Esc primeiro larga a operação e a ferramenta, como sempre; depois limpa a escolha e, no seguinte, fecha o grupo e o deixa escolhido. As faces do mesmo objeto que estão fora do grupo aberto ficam esmaecidas por um véu claro (menos no Raio X); linhas soltas não esmaecem. Com a câmera longe, uma peça do grupo com poucos milímetros, encostada numa de fora, pode receber parte do véu de trás. O véu fica por baixo das linhas-guia e das medidas, que continuam por cima. É só desenho: as medidas e a captura não mudam.
- **Caixa de seleção:** da esquerda para a direita, o grupo entra se está inteiro nela; da direita para a esquerda, se ela toca nele.
- **Empate:** quando uma face editável e uma que não é estão no mesmo lugar (até 0,001 mm), vale a editável. É o caso do desenho solto apoiado na face de um grupo.
- Abrir e fechar não são passos de desfazer.

## Ferramentas

| Ferramenta | Grupo fechado | Grupo aberto, dentro | Grupo aberto, fora |
|---|---|---|---|
| Linha, Retângulo, Círculo | O desenho nasce solto, ou na peça solta que toca. O grupo não é cortado. | Nasce na peça tocada, ou em peça nova do grupo. | Os pontos servem para alinhar; o desenho nasce no grupo e não gruda no que é de fora. |
| Puxar, Contorno, Borracha | Recusam, com aviso. A Borracha apaga a linha-guia, mesmo sobre um grupo. | Como numa peça solta. | Recusam, com aviso. |
| Mover, Girar, Escala | Valem para o grupo inteiro, inclusive o que está oculto nele. | Valem para o que foi escolhido. | Não pegam nada. |
| Cópia | Nasce outro grupo, igual. | As cópias ficam no grupo. | Não se aplica. |
| Delete | Apaga o grupo inteiro. | Apaga o escolhido. Sem nada dentro, o grupo some e fecha. | Não se aplica. |
| Juntar | Une todas as peças do grupo, e o resultado continua nele. Entre grupos diferentes, ou com peça solta, o resultado fica solto. Componente não entra na união. | Une as peças das faces escolhidas. | Não se aplica. |
| Agrupar | Grupo com peça solta vira um grupo só. | Recusa: feche o grupo antes. | Não se aplica. |
| Desagrupar | Desfaz o grupo. | Tira do grupo só as peças escolhidas. | Não se aplica. |
| Pintar | Pinta as faces do grupo que ainda não têm material, inclusive o que está oculto nele; Shift, todas. | Pinta a face; Shift, a peça inteira. | Recusa, com aviso. |
| Trena | Como sempre. | Como sempre. | Como sempre. |
| Virar chapa | O clique escolhe o grupo inteiro, e o comando pega todas as peças dele. Sem escolha, pega o desenho inteiro. | Pega só as peças das faces escolhidas. Sem escolha, pega o desenho inteiro. | Não pega peça do grupo. Clicar fora fecha o grupo e escolhe o que está fora; com Ctrl ou Shift, o clique de fora não muda a escolha. |

No Pintar, Alt copia o material da face para o balde em qualquer caso, e o modelo não muda. Detalhes em `modelo-livre-pintar.md`.

Ao desagrupar ou tirar peças, a que encosta em outra fica separada, em grupo de peça; a que não encosta volta a ser solta, menos a que tem etiqueta, está oculta ou contém componente ou outro grupo: essa continua em grupo de peça. A peça sem etiqueta leva a do grupo de onde saiu, e a de grupo oculto continua oculta.

## Bloqueio e peça oculta

- Grupo bloqueado se escolhe, mas não abre, e nenhum comando o muda nem o copia.
- Grupo com uma peça bloqueada abre, mas, fechado, recusa mover, girar, escalar, copiar, apagar, agrupar, desagrupar e juntar.
- O Juntar recusa um grupo com peça oculta.
- O Pintar pula a peça bloqueada: pinta o resto e a frase diz que ela ficou como estava. Num grupo bloqueado, nada muda.
