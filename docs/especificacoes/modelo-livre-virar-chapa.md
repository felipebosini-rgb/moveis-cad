# Virar chapa

Converte as peças de um modelo livre em chapas de um móvel, num passo só. Só serve a peça que é uma placa retangular de espessura constante. O resto continua no desenho, com o motivo.

## Onde fica e quando liga

- Painel: botão "Virar chapa", abaixo de Editar e Apagar, com o modelo livre selecionado. No modo de edição, o botão fica numa linha própria, perto do Juntar.
- Menu Móveis: item "Virar chapa…". Não há comando no botão direito.
- Liga quando o projeto não está só para leitura e a vista 3D está à mostra (aba grande, ou dividida com a Planta).
- Fora do modo, o modelo livre tem de ser o único item selecionado. No modo, nenhuma operação pode estar começada (arrasto, linha em curso ou borracha em uso).

## O que vira chapa

- Peça é um conjunto de faces ligadas entre si. Face sozinha não é peça e não aparece na janela. Componente aparece, sempre travado.
- Serve a peça de espessura constante, com bordas a 90 graus e contorno retangular, que está visível e não está em grupo bloqueado.
- Fica no desenho, travada, com o motivo escrito. Os principais: "é um componente do desenho"; "está oculta"; "está bloqueada"; "não é uma peça fechada" (falta face, ou ela se toca só por linha); "não tem espessura constante" (rebaixo, degrau ou vazio; se são duas peças grudadas, agrupe cada uma); "tem borda que não está a 90 graus"; "o contorno não é um retângulo" (uma peça em L, por exemplo).
- Também continuam no desenho: linhas soltas, faces soltas e as peças de fora da escolha. Uma linha sai com a peça só se as duas pontas estão numa peça convertida, no mesmo grupo, e ela não é lado de face que fica.

## Medidas e veio

- Comprimento é o lado maior e largura o menor, em milímetros, até três casas (por exemplo, "18,06"). Se a peça é quadrada, o comprimento é o eixo mais em pé.
- Espessura: a do material, se ele é chapa do projeto e difere da peça em até 0,05 mm. Senão, a desenhada.
- A espessura gravada tem de estar entre os limites de chapa da empresa (no padrão, de 3 a 40 mm). Fora deles, a peça fica no desenho com a frase "tem X mm de espessura; chapa vai de A a B mm".
- Veio: se o material tem veio, ele corre no comprimento ou na largura, conforme a pintura. Sem pintura, a sugestão não tem veio. Um material com veio, escolhido sem pintura, começa no comprimento.
- "Girar veio" troca o sentido. Trocar o material devolve o sentido da pintura.

## Material e pintura

- Sugestão: o material do projeto que pintou a peça, se é chapa e a espessura bate, mesmo que esteja "a definir" (nesse caso, a janela avisa). Senão, provisório: "Desenho · <material> · <espessura> mm (a definir)", ou "Desenho · Sem material · <espessura> mm (a definir)" quando não há pintura ou o material pintado não existe mais no projeto.
- Trocar: as setas andam entre "Sugestão", os materiais do projeto que servem (chapa, sem "a definir", espessura dentro da folga) e as chapas do catálogo da empresa que servem e que o projeto ainda não tem. Por nome, sem diferença de maiúscula; empate pelo projeto antes do catálogo. A do catálogo mostra "do catálogo" ao lado do nome (ex.: "Cinza 18 · do catálogo"). A sugestão inicial não muda.
- Chapa do catálogo: a cópia só entra no projeto ao virar a chapa, no mesmo passo. Se o código sumiu do catálogo, ou a espessura ou o veio mudaram desde a janela, a virada recusa com "Mudou" e nada grava.
- Sem opção: se a peça está provisória e nem o projeto nem o catálogo têm chapa da espessura dela, a linha do material avisa "Nenhuma chapa de <espessura> mm no projeto nem no catálogo".
- Chapa com material "a definir" trava o pedido de corte com FB026 até o material ser escolhido. A janela avisa.
- Ao virar, cada material provisório vira material novo do projeto, com a cor, a textura e a aparência do material pintado. Um provisório igual já existente é reaproveitado.
- Pintura que se perde: face com material diferente do da chapa, ou pintada com material que não existe mais no projeto. A janela avisa "Parte da pintura desta peça se perde na chapa." e o rodapé conta as peças marcadas nessa situação.
- Pinturas diferentes nas duas faces grandes: a janela avisa, e a chapa leva o material de maior área somada nas duas.

## Destino e resultado

- Destino: "Móvel novo", com o nome, o ambiente, a posição e as etiquetas do desenho; ou um móvel livre do mesmo ambiente, sem receita, em ordem de número. Um móvel existente mantém posição e número.
- Cada chapa leva o nome da peça e nasce sem fita e sem usinagem.
- Ao terminar, só o móvel fica selecionado. A mensagem diz quantas peças viraram chapa e quantas estão com material a definir.

## Sobra no desenho

- Com peça que fica, o desenho continua. A nota diz "O que não virar chapa continua no desenho."
- Sem nada que fique, o desenho sai do projeto, com as linhas-guia. A nota diz "O desenho sai do projeto, com as linhas-guia. Desfazer traz tudo de volta."

## Desfazer e recusas

- Um passo só, chamado "Virar chapa". Desfazer devolve o projeto como estava, com o desenho. Refazer leva de volta.
- Sem peça na escolha, a janela não abre, e a frase aparece no rodapé. Sem linha marcada, o botão "Virar chapa" fica apagado.
- Desenho mudado desde a abertura da janela, ou móvel escolhido que não recebe as peças: o projeto fica como estava, e a janela mostra a frase.

## Limites

- Só retângulo por enquanto. Peça em L, ou de contorno que não é retângulo, fica no desenho.
- Não cria fita nem ferragem.

## Código

- `crates/modelo_livre/src/placa.rs`: conta da peça (medidas, veio, pintura, motivos).
- `crates/editor/src/virar_chapa.rs`: linhas, material, limites e troca de material.
- `crates/editor/src/sessao/virar_chapa.rs`: preparo, gravação e desfazer.
- `crates/app/src/virar_chapa_ui.rs` e `crates/app/ui/virar_chapa.slint`: janela e comando.
- Testes: `crates/editor/tests/virar_chapa.rs`, `virar_chapa_gravar.rs` e `virar_chapa_realce.rs`.
