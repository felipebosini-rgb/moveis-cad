# Interface (UI) do Axiordos Arq

Situação: design aprovado pelo Felipe como referência em 4 de dezembro de 2026. As telas são um modelo visual: os dados são de exemplo e a maioria dos botões não faz nada.

Design: https://claude.ai/artifact/BhvzvGvpwiZJYpQsDaKSUR (canvas com as 9 telas, em 1440 × 900). É privado, abre na conta do Felipe.

## Visual

- **Design system Axiordos** (o mesmo do SGPC), com as cores Petróleo e creme:
  - petróleo `#15434d` na barra de cima e nos botões principais;
  - creme `#f7f2e9` no fundo e papel `#fffdf8` nos painéis;
  - tinta `#1d2a2d` no texto;
  - latão `#82601c` nos destaques (furos, chapas);
  - âmbar `#fbf1dc` nos avisos e verde `#e8f5ec` no que está ok.
- **Fontes:** Archivo para títulos, IBM Plex Sans para textos, IBM Plex Mono para números e rótulos.
- **Tamanhos:** botões e linhas clicáveis com 44 px de altura, campos com 40 px, cantos de 6 e 8 px.
- **Números** no formato brasileiro (2.750 mm, R$ 1.234,56).
- **3D** no estilo Maquete. O guia está em [2026-12-04-estilo-maquete.md](2026-12-04-estilo-maquete.md).

## Estrutura comum

- **Barra de cima, em petróleo:**
  - marca "AXIORDOS | Arq";
  - chave de módulo, com Marcenaria e Arquitetura;
  - menus;
  - à direita, o nome do projeto aberto e o botão de voltar ao modelo.
- **Três colunas na maioria das telas:** painel de escolha à esquerda, área de trabalho no meio e ajustes à direita.

## As telas

| # | Tela | Módulo | O que faz |
|---|---|---|---|
| 1 | Início · projetos | geral | Começar um projeto (cozinha, dormitório, planta, abrir .skp). Lista de projetos em cartões, filtrados pela situação (em projeto, orçamento, produção, entregue), com busca. Ao lado, a agenda da semana e os alertas. |
| 2 | Modelador 3D | Marcenaria | A tela principal, parecida com o SketchUp. Ferramentas à esquerda, com busca. No meio, a vista 3D, a planta e a elevação, mais as cenas e o estilo da face. À direita, o móvel selecionado com as chapas que ele gera, as etiquetas e o botão para enviar à fábrica. |
| 3 | Lista e plano de corte | Marcenaria | A lista de peças por material e o plano de corte de cada chapa, com aproveitamento e sobras. |
| 4 | Arquitetura · planta | Arquitetura | Planta baixa por pavimento, com ferramentas para construir e documentar. Vistas de planta, corte AA e fachada. Camadas, cômodo selecionado (área, perímetro, piso) e quadro de áreas. O móvel feito na Marcenaria aparece na planta. Botão para gerar a prancha. |
| 5 | Biblioteca de móveis | Marcenaria | Receitas de móveis paramétricos por categoria, com busca. A receita escolhida mostra as regras e o que ela gera. Botões para inserir no ambiente e para editar a receita. |
| 6 | Orçamento | Marcenaria | Custos agrupados por categoria ou por módulo. Margem e desconto recalculam o preço ao cliente. Aviso de preço de material desatualizado. |
| 7 | Prancha 2D | Marcenaria | Folha A3 com carimbo, em três pranchas: elevação, planta e detalhe; o gaveteiro com a lista de peças; a furação da lateral no sistema 32. Cotas e notas podem ser ligadas e desligadas. |
| 8 | Render e apresentação | Marcenaria | Câmeras salvas, estilo (realista, maquete, esboço), hora do dia (manhã, tarde, noite), materiais da cena, tamanho da imagem, e os botões para renderizar, salvar e enviar ao cliente. |
| 9 | Exportar para CNC | Marcenaria | Máquina de destino (seccionadora, router, furadeira, coladeira de borda). Tabela de chapas com peças, furos e tempo, e a prévia da chapa com as peças numeradas. Pós-processador, fresa e avanço. Verificações antes de enviar, como furo perto demais da borda. |

## O que já está decidido

- O usuário troca de **módulo** (Marcenaria ou Arquitetura) na barra de cima. Os menus e as ferramentas mudam com o módulo.
- O **tempo de máquina** na exportação vem do contorno das peças e do número de furos, e muda com o avanço.
- As **verificações** da exportação avisam, mas não bloqueiam o envio.
- **Render:** os estilos Maquete e Esboço saem na hora, direto da vista 3D. O Realista pede render.

## O que não está decidido

- Atalhos de teclado e menus completos.
- As telas de clientes, preços e materiais, máquinas e configurações (aparecem só no menu da tela inicial).
- Uma versão para tela pequena ou tablet.
