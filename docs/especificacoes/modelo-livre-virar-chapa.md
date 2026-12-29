# Virar chapa

Converte as peças de um modelo livre em chapas de um móvel, num passo só. Serve a peça de espessura constante cujo contorno é um retângulo, ou um retângulo com recortes (L, canto cortado a 45 graus, furo que atravessa). O resto continua no desenho, com o motivo.

## Onde fica e quando liga

- Painel: botão "Virar chapa", abaixo de Editar e Apagar, com o modelo livre selecionado. No modo de edição, o botão fica numa linha própria, perto do Juntar.
- Menu Móveis: item "Virar chapa…". Não há comando no botão direito.
- Liga quando o projeto não está só para leitura e a vista 3D está à mostra (aba grande, ou dividida com a Planta).
- Fora do modo, o modelo livre tem de ser o único item selecionado. No modo, nenhuma operação pode estar começada (arrasto, linha em curso ou borracha em uso).

## O que vira chapa

- Peça é um conjunto de faces ligadas entre si. Face sozinha não é peça e não aparece na janela. Componente aparece, sempre travado.
- Serve a peça de espessura constante, com bordas a 90 graus e contorno retangular ou com recortes, que está visível e não está em grupo bloqueado.
- Fica no desenho, travada, com o motivo escrito. Os principais: "é um componente do desenho"; "está oculta"; "está bloqueada"; "não é uma peça fechada" (falta face, ou ela se toca só por linha); "não tem espessura constante" (rebaixo, degrau ou vazio; se são duas peças grudadas, agrupe cada uma); "tem borda que não está a 90 graus"; "o contorno se toca ou se cruza em algum ponto" (um recorte que não passa na conta do contorno).
- Também continuam no desenho: linhas soltas, faces soltas e as peças de fora da escolha. Uma linha sai com a peça só se as duas pontas estão numa peça convertida, no mesmo grupo, e ela não é lado de face que fica.

## Medidas e veio

- Comprimento é o lado maior e largura o menor, em milímetros, até três casas (por exemplo, "18,06"). Se a peça é quadrada, o comprimento é o eixo mais em pé.
- Espessura: a do material, se ele é chapa do projeto ou do catálogo e difere da peça em até 0,05 mm. Senão, a desenhada.
- A espessura gravada tem de estar entre os limites de chapa da empresa (no padrão, de 3 a 40 mm). Fora deles, a peça fica no desenho com a frase "tem X mm de espessura; chapa vai de A a B mm".
- Veio: se o material tem veio, ele corre no comprimento ou na largura, conforme a pintura. Sem pintura, a sugestão não tem veio. Um material com veio, escolhido sem pintura, começa no comprimento.
- "Girar veio" troca o sentido. Trocar o material devolve o sentido da pintura.

## Material e pintura

- Sugestão: o material do projeto que pintou a peça, se é chapa e a espessura bate, mesmo que esteja "a definir" (nesse caso, a janela avisa). Senão, provisório: "Desenho · <material> · <espessura> mm (a definir)", ou "Desenho · Sem material · <espessura> mm (a definir)" quando não há pintura ou o material pintado não existe mais no projeto.
- Trocar: as setas andam entre "Sugestão", os materiais do projeto que servem (chapa, sem "a definir", espessura dentro da folga) e as chapas do catálogo da empresa que servem e que o projeto ainda não tem. Por nome, sem diferença de maiúscula; empate pelo projeto antes do catálogo. A do catálogo mostra "do catálogo" ao lado do nome (ex.: "Cinza 18 · do catálogo"). A sugestão inicial não muda.
- Chapa do catálogo: a cópia só entra no projeto ao virar a chapa, no mesmo passo. Se o código sumiu do catálogo, ou a espessura, o veio ou o nome mudaram desde a janela, a virada recusa com a frase "O desenho ou o catálogo mudou desde a conferência. Abra a janela de novo. Nada foi alterado." e nada grava.
- Sem opção: se a peça está provisória e nem o projeto nem o catálogo têm chapa da espessura dela, a linha do material avisa "Nenhuma chapa de <espessura> mm no projeto nem no catálogo".
- Chapa com material "a definir" trava o pedido de corte com FB026 até o material ser escolhido. A janela avisa.
- Ao virar, cada material provisório vira material novo do projeto, com a cor, a textura e a aparência do material pintado. Um provisório igual já existente é reaproveitado.
- Pintura que se perde: face com material diferente do da chapa, ou pintada com material que não existe mais no projeto. A janela avisa "Parte da pintura desta peça se perde na chapa." e o rodapé conta as peças marcadas nessa situação.
- Pinturas diferentes nas duas faces grandes: a janela avisa, e a chapa leva o material de maior área somada nas duas.

## Destino e resultado

- Destino: "Móvel novo", com o nome, o ambiente, a posição e as etiquetas do desenho; ou um móvel livre do mesmo ambiente, sem receita, em ordem de número. Um móvel existente mantém posição e número.
- Cada chapa leva o nome da peça e nasce sem fita. A usinagem que nasce é só o recorte da peça, um `Usinagem::Recorte` por sobra ou furo, em micrômetros, sem fita. Trocar material ou girar o veio não muda os recortes.
- Ao terminar, só o móvel fica selecionado. A mensagem diz quantas peças viraram chapa e quantas estão com material a definir.

## Peça recortada

- O que vira chapa inclui a peça em L, o canto cortado a 45 graus e o furo que atravessa. Exemplo: L de 600 × 400 × 18 com entalhe de 200 × 150 no canto vira chapa de 600 × 400 com um recorte. A janela diz "Sai de um retângulo de 600 × 400 mm com 1 recorte." (com dois ou mais, "com N recortes"), antes dos outros avisos. A face do desenho (210.000 mm²) é a chapa menos o recorte.
- Na lista de peças, a linha ganha "com recorte: ver desenho", depois do arremate da sobra, se houver. Na etiqueta, sai a linha "Com recorte: ver desenho", depois do nome, quando a etiqueta a mostra.

## Sobra no desenho

- Com peça que fica, o desenho continua. A nota diz "O que não virar chapa continua no desenho."
- Sem nada que fique, o desenho sai do projeto, com as linhas-guia. A nota diz "O desenho sai do projeto, com as linhas-guia. Desfazer traz tudo de volta."

## Desfazer e recusas

- Um passo só, chamado "Virar chapa". Desfazer devolve o projeto como estava, com o desenho. Refazer leva de volta.
- Sem peça na escolha, a janela não abre, e a frase aparece no rodapé. Sem linha marcada, o botão "Virar chapa" fica apagado.
- Desenho mudado desde a abertura da janela, ou móvel escolhido que não recebe as peças: o projeto fica como estava, e a janela mostra a frase.

## Curvas

- Arco é a sequência de 5 lados ou mais no mesmo círculo, com passo de até 15 graus entre um lado e o seguinte. Cada lado do arco é dividido em partes iguais até o desvio da corda ser de até 0,05 mm, e os pontos ficam no círculo.
- Por que arredondar: um tampo de 800 mm com 24 lados fica 3,4 mm para dentro do círculo no meio de cada lado. A versão arredondada leva a curva do desenho até a chapa.
- A caixa "Arredondar curvas" aparece na linha escolhida, abaixo do material e do giro, só quando a peça tem versão arredondada. Vem marcada. Desmarcada, a chapa sai com os lados do desenho e a janela diz "As curvas saem com os lados do desenho.". Marcar de novo volta à versão arredondada.
- A medida é a da curva. A versão arredondada mede 800 × 800 sempre. A versão com lados retos depende de onde caem os vértices: o disco de 800 mm com vértice nos quatro eixos (0, 90, 180 e 270 graus) mede 800 × 800; girado 7,5 graus, mede 793,2 × 793,2. Muda o número de pontos dos recortes (24 lados na facetada, 55 pontos por arco de canto na arredondada).
- Arco cortado por uma reta: as pontas ficam onde o desenho as pôs. Num tampo de 800 mm com 24 lados, a corda fica até 3,4 mm para dentro da curva, e a curva chega nessas pontas sem degrau.
- Octógono fica octógono: sem arco, a peça não tem a caixa.
- Elipse e curva que não é arco de círculo: a chapa sai com os lados do desenho e a janela diz "Parte da curva sai com os lados do desenho.". Não há caixa.
- Peça com arco e elipse: a caixa aparece, por causa do arco. Marcada, a janela diz "Parte da curva sai com os lados do desenho.". Desmarcada, ela diz só "As curvas saem com os lados do desenho.", sem o aviso da elipse.

## Limites

- Não cria ferragem. A fita se põe depois, pelo painel "Chapa livre" (ver "Depois de virar chapa").

## Depois de virar chapa

- Seleção: duplo clique no móvel sem receita e clique na chapa. O painel "Chapa livre" aparece na bandeja, no lugar do "Peça selecionada". Várias chapas selecionadas mudam num passo só.
- Material: a lista traz os materiais do projeto que são chapa e não estão "a definir", e as chapas do catálogo que o projeto ainda não tem (ao escolher uma, ela entra no projeto no mesmo passo). Primeiro vêm os da mesma espessura (folga de 0,05 mm); depois, sob "Outra espessura".
- Espessura: trocar o material muda a espessura da chapa para a do material. A face principal não sai do lugar: a posição leva a diferença no eixo local z. Em chapa importada, a face principal pode ser a de dentro; a regra é a mesma.
- Usinagem: a troca de espessura recusa a chapa com usinagem, exceto quando todas as usinagens são recortes que atravessam a chapa. A recusa não deixa nada trocado.
- Veio: "Veio: no comprimento", "Veio: na largura" ou "Sem veio" (material sem veio). Com chapas de veios diferentes, "Veio: varia". "Girar veio" só vale quando algum material tem veio.
- Fita: uma linha por borda (Comprimento 1, Comprimento 2, Largura 1 e Largura 2), com a fita atual e a medida da borda à direita. As setas ‹ › andam por "Sem fita" e pelas fitas (as que combinam com a chapa vêm primeiro). Com fitas diferentes entre as chapas, a linha mostra "varia", e a medida some se as chapas têm medidas diferentes.
- Fita nas quatro: repete a primeira fita que as bordas têm em comum, na ordem C1, C2, L1, L2. Fica apagado se nenhuma borda tem fita igual em todas as chapas. Tirar todas: fica apagado se não há fita.
- Realce: passar o mouse numa linha acende a face daquela borda na 3D, só com a 3D à mostra; ao sair da linha, o realce apaga.
- Sem nenhuma fita no projeto nem no catálogo, a tela mostra "Nenhuma fita no catálogo. Cadastre em Móveis > Catálogo da empresa.", e as setas ficam apagadas.
- Cada ação (material, veio, fita) é um passo de desfazer; trazer a cópia do catálogo e pôr a fita ou o material saem juntos no desfazer. Erro e aviso da ação somem quando o projeto muda por fora, como ao desfazer.
- Material "a definir" trava o pedido de corte com FB026 até ser escolhido (ver "Material e pintura").

## Código

- `crates/modelo_livre/src/placa.rs`: conta da peça (medidas, veio, pintura, motivos).
- `crates/editor/src/virar_chapa.rs`: linhas, material, limites e troca de material.
- `crates/editor/src/sessao/virar_chapa.rs`: preparo, gravação e desfazer.
- `crates/app/src/virar_chapa_ui.rs` e `crates/app/ui/virar_chapa.slint`: janela e comando.
- `crates/editor/src/chapa_livre.rs` e `crates/editor/src/sessao/chapa_livre.rs`: painel da chapa livre (material, veio, fita).
- `crates/editor/src/sessao/realce_da_borda.rs`: a face da borda acesa na 3D.
- `crates/app/src/chapa_livre_ui.rs` e `crates/app/ui/chapa_livre.slint`: painel da chapa livre na tela.
- Testes: `crates/editor/tests/virar_chapa_recorte.rs` (recorte: L, canto a 45 graus, furo, desfazer, gravar e abrir, verificação, área, troca de material, veio, espessura 18,04 e vértices a 0,002 mm), `crates/fabricacao/tests/peca_redonda.rs` (a peça B em L: contorno, DXF de corte, G-code, verificação e a lista com "com recorte: ver desenho"). `crates/editor/tests/virar_chapa.rs`, `virar_chapa_gravar.rs` e `virar_chapa_realce.rs`; `crates/editor/tests/chapa_livre.rs`.
