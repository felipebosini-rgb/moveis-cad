// Teste de navegador da parede vista de frente no iPad: ver a parede (P2a, "Detalhar parede") e corrigir medidas
// nela (P2b). A vista abre pelo painel da parede, mostra as cotas, o espelho dos dois lados, a volta à planta, o
// desfazer com limite, a largura estimada, os gestos, o layout nas duas orientações e um projeto do desktop com móveis.
// Serve o dist do trunk, abre a página num iPad (1180x820, com toque, escala 1) e confere:
//   1. a parede tocada por dentro abre o painel "Vista de dentro: ..."; "Detalhar parede" abre a vista; a corrente
//      de cotas soma a largura (±1), há pé-direito e altura de abertura, e só a janela tem peitoril;
//   2. espelho: o primeiro trecho de um lado é o último do outro (±1), e os dois lados são diferentes;
//   3. "Voltar para a planta" devolve a câmera da planta como estava; trocar de aba com a vista aberta a mantém;
//      (a) ampliada, trocar de aba e voltar: a câmera é a mesma; (b) "Ajustar", trocar de aba e voltar: a câmera
//      é a do enquadramento; (c) numa sala com divisória, "Ver do outro lado" mostra de novo o aviso de largura;
//   4. "Desfazer" na vista, sem mudança feita depois de abrir, mostra o limite e não muda a planta;
//   5. largura estimada: aviso e cota cinza; depois de travar a medida na planta, cota cheia e sem aviso;
//   6. um dedo arrasta, a pinça amplia, a caneta não cria nada, "Ajustar" volta ao enquadramento;
//   7. nas duas orientações (1180x820 e 820x1180): nada da parede debaixo da miniatura, textos de cota dentro
//      da folha, sem rolagem lateral;
//   8. obra com móveis (sem nível): uma parede com abertura abre a vista com título, cotas e formas (data-formas > 0);
//   9. parede que saiu do desenho (dividida, depois desfeita): volta à planta com o aviso;
//  10. desfazer dentro da vista: refazer, desfazer e o limite, com e sem "Ver do outro lado";
//  11. (o mesmo de 10, numa sala com divisória, com "Ver do outro lado" no meio);
//  12. a câmera ampliada sobrevive a "Salvar", e o aviso da abertura não repete;
//  13. parede solta: título "Parede solta", cota com "eixo" e o aviso do eixo;
//  14. corrigir a porta: 1000 no canto esquerdo; "Desfazer" volta, e o segundo mostra o limite;
//  15. largura e altura juntas pelo corpo da porta (500, 900 e 2000), na vista e no projeto;
//  16. pelo canto direito: com a largura estimada, a frase, "Ir para a planta" e sem teclado; travada na planta, 700;
//  17. não cabe: distância que não cabe (3400) dá erro, o projeto não muda, e "Cancelar" fecha;
//  18. pé-direito: 2600 vale para o cômodo e as 4 paredes; 1500 com porta de 2100 dá erro e nada muda;
//  19. explicações e fechar: largura, entre aberturas, Esc, o vazio, "Desfazer" e "Ver do outro lado";
//  20. janela: peitoril 1100; um dedo arrasta com o painel aberto; a caneta abre o painel;
//  21. layout com o painel e o erro de "não cabe", nas duas orientações;
//  22. teclado físico: dígitos, Enter confirma, Enter não confirma na explicação;
//  23. parede solta com porta: sem "Do canto direito"; o pé-direito dela explica;
//  24. nada gravado sem "Confirmar": Cancelar, Esc e o toque no vazio com 1000 digitado;
//  25. só leitura: numa aba só leitura, tocar na parede (na planta) mostra o aviso e a vista não abre;
//  26. "Desfazer" com o painel aberto e um valor digitado: o painel fecha e o projeto é o de antes do passo desfeito;
//  27. largura 900 e depois o canto direito (no painel): as cotas da vista são as que o painel mostrava;
//  28. toque com tremor (3 px) na porta: o painel abre e a câmera não se mexe;
//  29. caneta com o dedo apoiado: o dedo arrasta e fica; a caneta abre a porta, e a câmera é a do arrasto;
//  30. a porta (ou a janela) nasce "A DEFINIR": a frase na planta, a marca que só sai na vista com todas as medidas tocadas;
//  30b. o painel da porta na planta cabe em tela baixa (1180 x 746 e 820 x 1180): "Abrir para o outro lado" inteiro
//      no miolo, sem rolagem, folha de 500 px ou mais, teclas de 44 px ou mais;
//  31 a 39 (P3): marcar e confirmar a distância, corrigir o canto e a altura, apagar, o outro lado, o contador, o ponto
//      dentro da porta, a tela baixa, a medida digitada que não se perde (38a a 38e) e o recado dentro do painel
//      (39a a 39d: a frase de "Salvar" na metade direita, a tecla que a tira, o foco por cota com medida digitada, e o
//      painel que não cobre o ponto baixo em retrato);
//  40 (P3, a passagem): 40a ida, 40b sentido, 40c volta, 40d toque no meio (sobre a porta), 40d2 toque no "Voltar" no
//      meio, 40e tecla, 40f palma, 40g aba, 40h salvar não anima, 40i faixa acima da camada, 40j "Ver do outro lado" e o
//      sem movimento; 40k obra grande, com o relógio real (o intervalo entre quadros, sem conferir tempo);
//  41 a 41i (M3a-1): "Desenhar móvel" na vista da parede: o contorno com a caneta cria o balcão, com a medida exata (41);
//      tipos, o Aéreo com a base a 1450 mm, o Balcão que desce ao piso e "Cancelar" (41b); dedo, dois dedos e desligado
//      (41c); recusas: risco reto, contorno de 30 mm e de 2 mm, medida digitada (41d); "Marcar ponto", Esc e "Voltar para a
//      planta" (41e); o layout nas três telas (41f); traço interrompido (41g); mão apoiada e prévia aberta (41h); a barra,
//      o cabeçalho e a folha sem pular (41i). Capturas parede-41-previa.png e parede-41-criado.png;
//  42 a 42e (M3a-2): risco reto dentro de um móvel põe divisória (em pé) ou prateleira (deitada), com a frase na faixa:
//      a divisória e a prateleira no balcão, com o desfazer e o refazer (42); recusas com "Móvel novo" aberto, diagonal e
//      lateral (42b); a faixa ao ligar e o layout nas duas orientações (42c); o dedo (42d); a câmera ampliada, a recusa
//      dentro do painel da porta em 820 x 1180 e o "Ver do outro lado" tirando a faixa (42e). Captura parede-42-pecas.png;
//  43 a 43c (M3b-1, a parte 2): tocar no balcão abre o painel "Balcão" com as quatro cotas e sem teclado, a cota da
//      largura dá foco ao campo e "Confirmar" corrige (43); canto direito: 100 põe 3100 no esquerdo, e "Confirmar" sem
//      mudança não faz passo (43b); recusas, um caso por bloco: largura 5000, toque no vazio, na porta, noutro móvel,
//      "Salvar alterações" com medida digitada, e largura estimada com o canto direito cinza (43c). Na 43c, o toque no
//      vazio não põe recado (regra calada, como no 24);
//  43d aéreo (contorno na altura): "Do piso" 1450 no painel, as cotas horizontais abaixo da base, a cota do-piso; "Do piso"
//      1500 sobe o móvel 50 mm no projeto e a faixa diz "Aéreo corrigido."; aviso na lista com pé-direito e com janela; só
//      leitura (a vista não abre, e a faixa diz o aviso de sempre);
//  43e layout com o campo ativo e o teclado: Cancelar e Confirmar inteiros e sem nada por cima em 1180 x 820, 820 x 1180 e
//      1024 x 768 (capturas parede-43-movel-1180.png e parede-43-movel-820.png);
//  43f caneta com o painel do balcão aberto: toque curto sem tinta; risco reto põe a divisória; com 900 digitado, o risco é
//      recusado e o projeto não muda;
//  44 a 44e (M3b-1, contrato J3): "Desfazer" com o "Móvel novo" aberto tira só a prévia e o balcão fica (44); com a
//      pilha da vista vazia, o "Desfazer" da prévia fica habilitado e volta ao que era (44b); "Salvar" com a prévia
//      mantém o painel, o tipo, as medidas, o lado e a prévia, e "Criar" cria um móvel (44c); a prévia velha não volta
//      depois de "Cancelar", "Voltar para a planta" ou de um "Salvar" sem prévia (44d, três casos); a frase do pedido:
//      "Contorne o lugar..." com só o dedo, "Contorne com a caneta..." depois da caneta, e desligar tira a frase (44e);
//  43e, acréscimo (contrato L2): a lista de avisos confere o texto ("do pé-direito"); a 1180 x 820, com o balcão, o teclado
//      aberto e o erro da largura 5000, "Cancelar" e "Confirmar" inteiros e a frase do erro dentro da janela;
//  43g (contrato L2) móvel dentro de um vão: o toque no nicho abre o painel do nicho, e o toque no vão fora dele, o do vão;
//  44g (contrato L2) prévia por cima do balcão existente: o dedo no corpo do balcão não fecha nem troca o "Móvel novo"; "Criar" cria;
//  44f (contrato L2) aviso ao abrir a parede, pelo caminho do iPad: com o balcão fora da parede corrigida para 2500, a frase
//      aparece, sai em 6 s, não volta com "Salvar", e não fica na faixa da planta quando se volta antes dos 6 s; a parede
//      vizinha não tem aviso. É o último bloco e exige o `trunk build` refeito depois do `croqui_movel`;
//  45 a 45d (M3b-2, "Apagar" no painel do móvel): o balcão some na hora, com a faixa "Balcão apagado. Desfazer volta
//      atrás.", as formas do desenho da parede diminuem e voltam com "Desfazer", e "Refazer" na vista (45); com 900 digitado, "Apagar" apaga e "Desfazer" volta com 800 (45b);
//      apagar, "Salvar", recarregar e reabrir: o "Desfazer" da planta começa desabilitado, "Apagar" pelo painel tira o
//      balcão e "Desfazer" o devolve com 800 (45c); o rodapé com "Apagar", "Cancelar" e "Confirmar" inteiro e numa linha
//      em três telas, com a captura parede-45-apagar-820.png (45d); o balcão em L do arquivo `parede-do-windows.axarq`
//      (não simples): "Apagar" põe a pergunta, sem campo nem teclado; "5", Enter e Esc não tiram nada, "Voltar" volta,
//      dois cliques seguidos no "Apagar" do rodapé não tiram o L, nas três telas (45e);
//      e a segunda "Apagar" tira o L com a faixa certa; "Desfazer" devolve o projeto igual (45e, captura
//      parede-45-pergunta-820.png);
//  45f (M3b-2, contrato Q3d): balcão com bancada na parede de cima: "Apagar" põe a pergunta, o toque em B e em A com a
//      pergunta, "Voltar" e "Cancelar", dois cliques na borda e "Apagar" duas vezes (sobram 2, iguais por id); um risco
//      em pé no meio do B antes de tudo (6b);
//  46g (M3b-2, contrato Q3d): peça que não cabe: "1 divisória não cabe neste móvel.", "Ver", 200 e "Confirmar", "Desfazer",
//      100 recusado, "Tirar", e o contorno de dentro do L abre o móvel; captura parede-46g-nao-cabe-1180.png com o teclado;
//  46c, acréscimo: a divisória com prateleira dos dois lados abre "Divisória" a 8 px de cada lado da chapa (6a);
//      e, com a pergunta de "Tirar", tocar no corpo do móvel longe das peças e na prateleira a mantém;
//  45f, passo 5: antes do "Apagar", o ponto do corpo de B sobre a divisória abre "Divisória" (e "Cancelar" fecha);
//  46d, a e b: "Medidas do móvel" sem medida troca para "Balcão" (cota do móvel, sem a da peça); com 900 na largura,
//      tocar na divisória recusa e o 900 fica;
//  46e (contrato Q3e, passo 4): o contorno de dentro de B cabe no retângulo de B, e tocar no centro abre "Balcão";
//  46h: móvel largo (1200 a 3800) em 1180 x 820: o painel da divisória não cruza a peça nem a cota, e o campo diz 300;
//  46f e 46g: o teclado inteiro (`conferirTeclas43e`) além do rodapé; 46g exige o título "Balcão" no painel de A;
//  47 (cor dos botões): nenhum botão visível com a cor do navegador (rgb(0, 0, 0)), nem com a que o navegador dá a um
//      botão desabilitado sem classe (medida na própria página). Em 1180 x 820 (iPad, o tamanho da página do bloco): a lista
//      de projetos (com um projeto salvo), o painel do móvel ("Balcão", pelo vão), o da divisória, o "Móvel novo" (pelo
//      contorno), a grade "Marcar ponto" e a planta com o painel da porta; no painel do móvel, o campo na cor do texto
//      (rgb(29, 29, 27)). Em 402 x 714 (iPhone): só a planta com o painel da porta, depois de trocar o tamanho. 375 x 667
//      não entra no bloco 47;
//  47b (iPhone, 402 x 714 e 375 x 667; capturas com deviceScaleFactor 2): o painel do balcão com um campo ativo e sem
//      erro (as teclas inteiras e sem rolar, "Apagar", "Cancelar" e "Confirmar" numa linha, com 44 px ou mais, e o rótulo
//      "Do canto esquerdo (mm)" numa linha em 402);
//  47c (iPhone, só 402 x 714): com erro (altura 3000), a frase, as 13 teclas inteiras e sem rolar, e os três botões;
//  47d (iPhone, só 402 x 714): a divisória com "Medidas do móvel", "Tirar", "Cancelar" e "Confirmar" inteiros;
//  47h (iPhone, só 402 x 714; a segunda, com erro): o "×" de uma aba com alteração não salva abre a pergunta por cima do
//      painel preso, com os três botões inteiros e cada um no próprio centro; "Cancelar" da pergunta a tira, e o painel
//      fica com o que estava digitado;
//  47i (iPhone, 402 x 714 e 375 x 667): o painel "Corrigir medida" da cota de parede inteiro na janela, com as teclas, a
//      caixa "Travar esta medida", "Cancelar" e "Aplicar";
//  47e, 47f, 47g (iPhone, 402 x 714; 47e também em 440 x 956): a folha com o mesmo tamanho antes do toque e com o painel
//      aberto; com o painel aberto e a página rolada ao fim, o painel no lugar e a folha a 60 px ou menos do alto; "Cancelar"
//      e "Voltar para a planta" alcançável ao rolar para o alto; o painel de medida da planta inteiro na janela, com as teclas;
//  48 (M3b, balcão de 3000, mais largo que a chapa de 2750; escala 2): "Confirmar" abre a pergunta "Dividir em módulos?"
//      sem teclado nem campo; "−" (desabilitado no 2), "+" (3), "5" e Enter não mudam nada; nos três tamanhos, os botões
//      inteiros e numa linha, o miolo sem rolar e as frases na janela (capturas parede-48-pergunta-402, -375 e -1024); "Voltar"
//      e Esc devolvem o painel com 3000; um toque duplo em "Confirmar" não cria; "Criar 2 módulos" fecha o painel, a faixa
//      diz a frase e o projeto tem dois balcões de 1500 mm (captura parede-48-criados-402); "Desfazer" devolve o projeto
//      igual; com divisória no balcão, 3000 pergunta "Criar ao lado" (M6b), sem erro; dois toques em "Voltar" (402,
//      375, 1024 e 820 x 1180) deixam o painel com 3000; o toque duplo em "Confirmar" cai no ponto comum às duas caixas
//      ("Criar 2 módulos" e "Confirmar"); com a pergunta na tela, "Salvar alterações" e "Móvel" dizem "Crie os módulos ou
//      toque em Voltar primeiro."; a cota da largura não muda a pergunta, e depois de criar a vista mostra os dois balcões;
//      a faixa dos módulos fica por cima da miniatura em 402 e 375; as cotas do canto e da largura, tocadas com a pergunta
//      na tela, não trocam o campo ativo; com "Móvel" ligado, um risco reto na parede diz a frase da pergunta (1024 x 768);
//  48b: 3000 por 800, "+" e "Criar 3 módulos": três balcões de 1000 mm, de altura 800 (painel), "Desfazer" devolve;
//  48c: balcão a 500 na parede de 4001, largura 3600: o erro do canto direito, sem pergunta, e o projeto igual;
//  49 (M5, traço de 3000, mais largo que a chapa): o "Móvel novo" pergunta "Dividir em 2 módulos de 1500 mm?" com a prévia
//      repartida em uma divisa (49); "+", "Nicho" e "Balcão" mantêm 3; "Salvar alterações" devolve a prévia com 3; Enter não
//      cria; "Criar" cedo, com o clique dentro da página assim que o botão aparece, não cria; "Criar 2 módulos" cria dois
//      de 1500 mm, e "Desfazer" devolve; "Cancelar" não grava; altura de 3000 não tem pergunta nem "Criar" (49);
//  49b (M5, os casos que a 49 não cobre): Esc com a pergunta fecha a prévia sem gravar (a); "Desfazer" da barra só tira a
//      prévia e o desenho segue (b); risco reto com a pergunta põe o recado "Crie ou cancele..." e um contorno de 800 troca a
//      prévia (c); dois cliques seguidos em "Criar 2 módulos", "Nicho", "+" e "−" a 820 x 1180, com o traço de 4001 (d); "Balcão"
//      recusado no meio da pergunta de "Aéreo", e "Aéreo" de volta com 3 (e); 820 x 1180 com a pergunta à vista (f);
//  43e, acréscimo (1024 x 768, com o aéreo): o "0" e a vírgula são conferidos rolando o miolo (`conferirRolagem43e`);
//  50 (M6b, móvel com peças): balcão de 800 com divisória e 3000: "Criar ao lado 1 módulo vazio de 2200 mm?", "+" e
//      "Voltar", a pergunta em 402 e 375 (capturas parede-50-402.png e -375.png), "Criar 1 módulo" (o balcão fica, o
//      vazio encosta) e "Desfazer"; "Do canto direito" 100 (balcão em 3101, vazio em 901, parede de 4001); o caso 3b, sem
//      distância digitada (o balcão não sai do lugar, vazio em 901); 2800 com 2600 no balcão
//      (diferença de 200: erro no painel, nada gravado);
//  51 a 51g (Q3c, Q3d): a tubulação do ponto gravado. 51: "Cima" e "Baixo" ligam com o painel aberto, as linhas, as
//      duas faixas, a legenda embaixo da folha e os dois "Desfazer"; 51b: "Esquerda" com 900 digitado (a faixa vai do
//      ponto ao canto esquerdo, o sentido gravado é o da parede); 51c: a pergunta "Tirar o caminho…" (o segundo trecho
//      tem 800 mm para a direita, "Voltar" põe os campos de volta, "Tirar" deixa o painel com "Fechar", Esc é
//      "Voltar", Enter não faz nada, o toque no próprio ponto mantém a pergunta e o toque duplo em "Cima" com o tipo
//      armado não põe ponto novo); 51d: o ponto novo não mostra a seção; 51e: o painel no celular (402 x 714, 375 x 667,
//      1180 x 820; capturas parede-51-375.png e -402.png); 51f: toque duplo em "Voltar" e "Tirar" com 900 digitado
//      (375 x 667, 402 x 714, 1180 x 820); legenda sem ponto (sem legenda) e com tomada sem caminho (a frase); 51g:
//      no celular, 375 x 667 e 402 x 714: "Cima" e "Baixo" com duas faixas dentro da folha e a legenda (capturas
//      parede-51g-375.png e -402.png), e um ponto sem altura com "Baixo" (sem rolagem, linha e frase SEM_ALTURA);
//  52b (Q4b): quatro curvas escondem "Faz curva"; "Tirar curva" tira a última e o novo último vai até a borda; apagar o número grava sem medida; 0 recusado com a frase; 600 com a altura; "Cima" com 700 digitado pergunta e "Voltar" traz o 700; a altura com 900 continua;
//  52c: subida de 2000 num ponto a 1100: a frase de "passa" em alerta (role status), em âmbar (rgb 138, 75, 0), na vista;
//  52d (toque duplo, 375 x 667 e 1180 x 820): dois "Faz curva" deixam a escolha aberta; dois "Direita" criam uma curva só e nenhum dígito; dois "Tirar curva" tiram uma só;
//  52e (375 x 667 e 402 x 714): o trecho aberto e o teclado inteiros no miolo, sem rolagem lateral, botões de 44 px; depois o fluxo do 52 inteiro. Capturas parede-52-375.png, parede-52-402.png (com o trecho aberto) e parede-52-1180.png (no fim), escala 2.
//  52b (f) (Q4f, 1180 x 820): 900 na altura, 700 no trecho 0 e "Faz curva": grava o 700, a altura segue 900 sem gravar;
//  52f (Q4f, 1180 x 820, teclado físico): 1500 logo depois de "Vira para Direita" e Enter; 0 e Enter seguram com a frase; 700 e Esc descartam; 800 com Tab até "Faz curva" e Enter;
//  52g (Q4f, 1180 x 820, dois caminhos): 650 no Cima e "Faz curva" do Baixo; cada nota no seu lado; 700 some só a do Cima; "Tirar curva" do Baixo e um "Desfazer" devolvem os dois;
//  52h (Q4f, 375 x 667, dois caminhos): 0 seguro em "Confirmar", outro lado, outro campo e outro trecho, com a frase inteira no miolo rolado ao topo;
//  52i (Q4f, 1180 x 820): "Tirar curva" com número em cima 500, direita 800, cima (700 no Sobe; 900 no segundo);
//  52d completar (Q4f, 375 x 667 e 1180 x 820): (a) toque duplo no trecho gravado, no mesmo lugar; (b) "Vira para Direita" e "Tirar curva" em menos de 500 ms; (c) "Vira para Direita" e o "7" em seguida;
//  52j (Q4f, 1180 x 820): rodapé do ponto gravado: "Fechar" depois de gravar um lado, "Cancelar" com 800 digitado, "Fechar" com o 800 gravado;
//  52k (Q4f, 1180 x 820): "Faz curva" e, sem espera, "Voltar para a planta" no mesmo evaluate: sem "Ocorreu um erro interno" e sem erro de página.
//  52l (Q4g, 375 x 667 e 1180 x 820): o teclado não sobe quando a nota do trecho some com o primeiro dígito ("5" no mesmo lugar depois do "7"); com a nota de "passa" (cima 2000), "1100" pelas teclas guardadas antes do primeiro dígito.
//  52m (Q4g, 375 x 667): "Faz curva" do Baixo com a linha "Vira para:" inteira no miolo; sem rolar antes, ela não caberia.
//  os blocos 3, 14 e 28 também rodam "(com movimento)", com o mesmo corpo (a passagem anima de verdade);
//  60 a 69 (contrato 3b, parte 2): o celular na parede de frente (402 x 874 e 874 x 402): comandos alcançáveis, voltar, salvar com
//      medida digitada, desfazer da prévia e da janela, "Mais", teclado inteiro, dedo desligado, girar e só leitura.
//  por último: nenhum erro no console.
// Capturas nos blocos 1, 2, 7, 8, 13, 14, 16, 18, 20, 21, 23, 30, 30b, 37 (ponto-grade-*, ponto-novo-*) e 39
// (ponto-recado-*) (AXIORDOS_CAPTURAS). O bloco 7 tem porta a 97 mm do canto e janela.
//
// Uso (depois de `trunk build --release` em crates/web):
//   NODE_PATH=/opt/node-tools/node_modules node crates/web/testes/parede.mjs
//
// Variáveis: AXIORDOS_DIST (pasta do build; padrão ../dist), AXIORDOS_CAPTURAS (pasta das capturas; padrão /tmp) e
// AXIORDOS_SO (só roda os blocos cujo nome começa por ele, ex.: AXIORDOS_SO=40; sem ele, roda tudo; se nenhum bloco
// começar por ele, falha com "nenhum bloco rodou").

import { createServer } from 'node:http';
import { readFile, stat, mkdtemp } from 'node:fs/promises';
import { extname, join, normalize, dirname, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { inflateRawSync } from 'node:zlib';
import { isDeepStrictEqual } from 'node:util';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const AQUI = dirname(fileURLToPath(import.meta.url));
const DIST = process.env.AXIORDOS_DIST ?? join(AQUI, '..', 'dist');
const OBRA = join(AQUI, 'dados', 'obra-com-moveis.axarq');
const CAPTURAS = process.env.AXIORDOS_CAPTURAS ?? '/tmp';
const SO = process.env.AXIORDOS_SO ?? '';
// Quantos blocos rodaram (com AXIORDOS_SO, zero é falha: o filtro não casou com nenhum).
let blocosRodados = 0;

const TIPOS = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
};

// As flags do WebGPU por software (as mesmas de `croqui.mjs`): a aba 3D da página precisa delas para carregar.
const ARGS_WEBGPU = [
  '--enable-unsafe-webgpu',
  '--enable-features=Vulkan,SkipGpuWatchdog',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--use-angle=vulkan',
];

const OPCOES_IPAD = {
  viewport: { width: 1180, height: 820 },
  deviceScaleFactor: 1,
  isMobile: true,
  hasTouch: true,
  acceptDownloads: true,
};

// A armação do `croqui.mjs` (servidor, `bloco`, `confere`, erros do console): copiada por nome, sem alterar nada.
const errosGerais = [];

const falhas = [];

function confere(condicao, descricao) {
  console.log(`${condicao ? 'ok   ' : 'FALHA'} ${descricao}`);
  if (!condicao) falhas.push(descricao);
}

const GANCHO = `
  const Original = window.Worker;
  window.Worker = function (...args) {
    const worker = new Original(...args);
    (window.__workers ??= []).push(worker);
    return worker;
  };
`;

function servir() {
  const servidor = createServer(async (pedido, resposta) => {
    try {
      const caminho = normalize(decodeURIComponent(new URL(pedido.url, 'http://x').pathname));
      let arquivo = join(DIST, caminho === '/' ? 'index.html' : caminho);
      if (arquivo !== DIST && !arquivo.startsWith(DIST + sep)) throw new Error('fora da pasta');
      if ((await stat(arquivo)).isDirectory()) arquivo = join(arquivo, 'index.html');
      const corpo = await readFile(arquivo);
      resposta.writeHead(200, { 'content-type': TIPOS[extname(arquivo)] ?? 'application/octet-stream' });
      resposta.end(corpo);
    } catch {
      resposta.writeHead(404, { 'content-type': 'text/plain' });
      resposta.end('nao encontrado');
    }
  });
  return new Promise((ok) => servidor.listen(0, '127.0.0.1', () => ok(servidor)));
}

function ligarErros(pagina, erros) {
  pagina.on('pageerror', (erro) => erros.push(`excecao: ${erro.message}`));
  pagina.on('console', (msg) => {
    if (msg.type() === 'error') erros.push(`console: ${msg.text()}`);
  });
}

async function novoContexto(navegador, movimento = false, escala = 1) {
  // com movimento, a passagem anima (blocos 40 e os repetidos "(com movimento)"); sem, a passagem nem começa
  // `escala` é o deviceScaleFactor (2 para as capturas nítidas do bloco 47); a medida em px da página não muda
  const contexto = await navegador.newContext({
    ...OPCOES_IPAD,
    deviceScaleFactor: escala,
    reducedMotion: movimento ? 'no-preference' : 'reduce',
  });
  await contexto.addInitScript(GANCHO);
  return contexto;
}

function arquivo(nome, bytes) {
  return { name: nome, mimeType: 'application/octet-stream', buffer: bytes };
}

async function esperarLista(pagina) {
  await pagina.waitForSelector('h2:has-text("Projetos neste aparelho")', { timeout: 30_000 });
}

async function esperarTexto(pagina, texto, limiteMs = 20_000) {
  await pagina.waitForFunction((t) => document.body.innerText.includes(t), texto, { timeout: limiteMs });
}

async function capturar(pagina, nome) {
  await pagina.screenshot({ path: join(CAPTURAS, nome) }).catch((erro) => confere(false, `captura ${nome} falhou: ${erro.message}`));
}

async function clicarAba(pagina, nome) {
  await pagina.locator('nav.abas').getByRole('tab', { name: nome, exact: true }).click();
}

async function abaEscolhida(pagina) {
  return pagina.locator('nav.abas [role=tab][aria-selected=true]').innerText().catch(() => '');
}

const transformacaoDaCamera = (pagina) => pagina.evaluate(() => document.querySelector('g.camera').getAttribute('transform'));

async function camera(pagina) {
  return pagina.evaluate(() => {
    const svg = document.querySelector('svg.folha');
    const r = svg.getBoundingClientRect();
    const [a, , , d, e, f] = svg
      .querySelector('g.camera')
      .getAttribute('transform')
      .replace(/matrix\(|\)/g, '')
      .trim()
      .split(/\s+/)
      .map(Number);
    return { a, d, e, f, esquerda: r.left + svg.clientLeft, topo: r.top + svg.clientTop, altura: r.height, largura: r.width };
  });
}

// Espera a folha parar: o tamanho dela e a câmera iguais por 6 quadros seguidos. Ao voltar de outra aba a folha é
// montada de novo e a câmera enquadra mais de uma vez; medir no meio disso dava posição velha.
async function esperarFolhaParada(pagina) {
  await pagina.evaluate(() => new Promise((ok, falha) => {
    const inicio = performance.now();
    let anterior = null;
    let iguais = 0;
    const quadro = () => {
      const svg = document.querySelector('svg.folha');
      if (!svg) {
        anterior = null;
        iguais = 0;
      } else {
        const r = svg.getBoundingClientRect();
        const camera = svg.querySelector('g.camera');
        const estado = [camera ? camera.getAttribute('transform') : '', r.left, r.top, r.width, r.height].join('|');
        iguais = estado === anterior ? iguais + 1 : 1;
        anterior = estado;
        if (iguais >= 6) return ok();
      }
      if (performance.now() - inicio > 5000) return falha(new Error('a folha não parou em 5 s'));
      requestAnimationFrame(quadro);
    };
    requestAnimationFrame(quadro);
  }));
}

function naTela(cam, x, y) {
  return [cam.esquerda + cam.a * x + cam.e, cam.topo + cam.d * -y + cam.f];
}

async function tracar(pagina, pontosMm, { tipo = 'pen', id = 1 } = {}) {
  const cam = await camera(pagina);
  let semente = 7 + id;
  const tremor = () => {
    semente = (semente * 1103515245 + 12345) % 2147483648;
    return ((semente / 2147483648) * 3 - 1.5);
  };
  const pontos = [];
  for (let i = 0; i < pontosMm.length - 1; i++) {
    const [x0, y0] = pontosMm[i];
    const [x1, y1] = pontosMm[i + 1];
    for (let k = 0; k < 6; k++) {
      const t = k / 6;
      const [px, py] = naTela(cam, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
      pontos.push([px + tremor(), py + tremor()]);
    }
  }
  const [ux, uy] = naTela(cam, pontosMm.at(-1)[0], pontosMm.at(-1)[1]);
  pontos.push([ux, uy]);
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x: pontos[0][0], y: pontos[0][1] },
    ...pontos.slice(1).map(([x, y]) => ({ t: 'pointermove', id, tipo, x, y })),
    { t: 'pointerup', id, tipo, x: pontos.at(-1)[0], y: pontos.at(-1)[1] },
  ]);
}

async function enviar(pagina, eventos) {
  await pagina.evaluate((lista) => {
    const svg = document.querySelector('svg.folha');
    for (const e of lista) {
      svg.dispatchEvent(
        new PointerEvent(e.t, {
          pointerId: e.id,
          pointerType: e.tipo,
          isPrimary: e.id === 1,
          clientX: e.x,
          clientY: e.y,
          button: 0,
          buttons: e.t === 'pointerup' || e.t === 'pointercancel' ? 0 : 1,
          bubbles: true,
          cancelable: true,
        }),
      );
    }
  }, eventos);
}

function arrastePx(id, tipo, de, ate, passos = 4) {
  const eventos = [{ t: 'pointerdown', id, tipo, x: de[0], y: de[1] }];
  for (let i = 1; i <= passos; i++) {
    const t = i / passos;
    eventos.push({ t: 'pointermove', id, tipo, x: de[0] + (ate[0] - de[0]) * t, y: de[1] + (ate[1] - de[1]) * t });
  }
  return eventos;
}

const RETANGULO = [
  [-2000, -1500],
  [2000, -1500],
  [2000, 1500],
  [-2000, 1500],
  [-2000, -1500],
];

const DIVISORIA = [
  [0, -1500],
  [0, 1500],
];

async function ajustar(pagina) {
  // No celular, o "Ajustar" está no painel "Mais" da barra de baixo: abre o "Mais" antes (como no croqui.mjs).
  if ((await pagina.locator('.barra-de-baixo').count()) > 0) {
    await pagina.getByRole('button', { name: 'Mais', exact: true }).click();
    await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
  }
  await pagina.getByRole('button', { name: 'Ajustar', exact: true }).click();
}

const PASTA_TEMP = await mkdtemp(join(tmpdir(), 'croqui-'));

function lerZip(bytes) {
  const fim = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  if (fim < 0) throw new Error('zip sem diretório central');
  const quantas = bytes.readUInt16LE(fim + 10);
  let p = bytes.readUInt32LE(fim + 16);
  const entradas = {};
  for (let i = 0; i < quantas; i++) {
    if (bytes.readUInt32LE(p) !== 0x02014b50) throw new Error('diretório central inválido');
    const metodo = bytes.readUInt16LE(p + 10);
    const comprimido = bytes.readUInt32LE(p + 20);
    const nomeLen = bytes.readUInt16LE(p + 28);
    const extraLen = bytes.readUInt16LE(p + 30);
    const comentLen = bytes.readUInt16LE(p + 32);
    const local = bytes.readUInt32LE(p + 42);
    const nome = bytes.toString('utf8', p + 46, p + 46 + nomeLen);
    const inicio = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28);
    const dados = bytes.subarray(inicio, inicio + comprimido);
    entradas[nome] = metodo === 0 ? Buffer.from(dados) : inflateRawSync(dados);
    p += 46 + nomeLen + extraLen + comentLen;
  }
  return entradas;
}

// No tablet, o nome, o resumo e o "Exportar" da Planta e do 3D ficam no "Mais" do cabeçalho; no celular, na página.
// Devolve onde procurar (o painel aberto, ou a página).
async function abrirMaisDoProjeto(pagina) {
  if ((await pagina.locator('body.tablet.com-projeto').count()) === 0) return pagina.locator('main.corpo');
  const painel = pagina.locator('section.mais-do-projeto');
  if ((await painel.count()) === 0) await pagina.locator('header.barra-celular button.botao-mais').click();
  await painel.waitFor({ timeout: 20_000 });
  return painel;
}

async function fecharMaisDoProjeto(pagina) {
  const painel = pagina.locator('section.mais-do-projeto');
  if ((await painel.count()) === 0) return;
  await painel.getByRole('button', { name: 'Fechar', exact: true }).click();
  await painel.waitFor({ state: 'detached', timeout: 20_000 });
}

async function exportarProjeto(pagina) {
  const atual = await abaEscolhida(pagina);
  await clicarAba(pagina, 'Planta');
  const onde = await abrirMaisDoProjeto(pagina);
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    onde.getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  const caminho = join(PASTA_TEMP, `exp-${Date.now()}-${Math.random().toString(36).slice(2)}.axarq`);
  await download.saveAs(caminho);
  if (atual) await clicarAba(pagina, atual);
  if (atual === 'Planta' || atual === '3D') await fecharMaisDoProjeto(pagina);
  if (atual === 'Croqui') await esperarFolhaParada(pagina);
  return JSON.parse(lerZip(await readFile(caminho))['projeto.json'].toString('utf8'));
}

async function avisoDaFolha(pagina) {
  const faixa = pagina.locator('.faixa-folha');
  return (await faixa.count()) > 0 ? faixa.first().innerText() : null;
}

async function novoProjeto(pagina, nome) {
  await pagina.getByRole('button', { name: 'Novo projeto', exact: true }).click();
  if (nome) await pagina.locator('section.novo-projeto input.campo').fill(nome);
  await pagina.getByRole('button', { name: 'Criar', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
}

async function paginaNova(contexto, erros) {
  const pagina = await contexto.newPage();
  ligarErros(pagina, erros);
  await pagina.goto(base, { waitUntil: 'load' });
  await esperarLista(pagina);
  return pagina;
}

async function bloco(nome, corpo, { movimento = false, escala = 1 } = {}) {
  if (SO && !nome.startsWith(SO)) return;
  blocosRodados += 1;
  const contexto = await novoContexto(navegador, movimento, escala);
  const erros = [];
  try {
    await corpo(contexto, erros);
  } catch (erro) {
    falhas.push(`excecao em "${nome}": ${erro.message}`);
    console.log(`FALHA excecao em "${nome}": ${erro.message}`);
  } finally {
    await contexto.close();
  }
  errosGerais.push(...erros);
}

async function tocarPx(pagina, x, y, tipo = 'touch', id = 1) {
  await enviar(pagina, [
    { t: 'pointerdown', id, tipo, x, y },
    { t: 'pointerup', id, tipo, x, y },
  ]);
}

async function tocarMm(pagina, x, y, tipo = 'touch') {
  const cam = await camera(pagina);
  const [px, py] = naTela(cam, x, y);
  await tocarPx(pagina, px, py, tipo);
}

async function digitarNoTeclado(pagina, texto) {
  const teclado = pagina.getByRole('group', { name: 'Teclado da medida' });
  for (const c of texto) {
    await teclado.getByRole('button', { name: c === '.' ? ',' : c, exact: true }).click();
  }
}

function ferramenta(pagina, nome) {
  return pagina.getByRole('radio', { name: nome, exact: true });
}

// No iPad a folha ficou mais estreita (1 px vale mais milímetros, e o traço sai 4 mm menor): se os botões de zoom
// estão na tela (o `.zoom-do-pe`), toca em "Aproximar" UMA vez antes de traçar o retângulo de 4 x 3 m.
async function aproximarSePreciso(pagina) {
  if ((await pagina.locator('.zoom-do-pe').count()) > 0) {
    await pagina.getByRole('button', { name: 'Aproximar', exact: true }).click();
  }
}

// Voltar à lista (o "Projetos"): no tablet fica no cabeçalho `header.barra-celular`; fora dele, em `nav.projetos-abertos`.
async function irParaALista(pagina) {
  const botoes = pagina.locator('nav.projetos-abertos button.projetos-lista, header.barra-celular button.projetos-lista');
  const quantos = await botoes.count();
  for (let i = 0; i < quantos; i += 1) {
    if (await botoes.nth(i).isVisible()) {
      await botoes.nth(i).click();
      break;
    }
  }
  await esperarLista(pagina);
}

async function salaComDivisoria(pagina, { divisoria = true, tipo = 'pen' } = {}) {
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO, { tipo });
  if (divisoria) await tracar(pagina, DIVISORIA, { id: 2 });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
}

// A faixa da folha ou da vista (informação e falha), como texto.
const textoDaFaixa = (pagina) => pagina.locator('.faixas-folha').innerText().catch(() => '');

// Quantas paredes o projeto tem agora (o export lê o projeto; a vista é refeita ao voltar da aba).
const contarParedes = async (pagina) => Object.keys((await exportarProjeto(pagina)).paredes).length;

// Um botão da parede de frente, pelo começo do nome: os da barra da vista ou, no celular e no tablet, os do cabeçalho
// ("Desfazer", "Refazer", "Salvar"). O nome do projeto também é um botão do cabeçalho: não o batize com um desses nomes.
const botaoDaVista = (pagina, nome) => pagina.locator('section.vista-parede, header.barra-celular').getByRole('button', { name: nome });

// Parede solta, longe da sala (x de 5000 a 6500 mm, sem cômodo em volta).
const SOLTA = [
  [5000, 0],
  [6500, 0],
];
// A mensagem do limite do "Desfazer" da vista.
const MSG_LIMITE = 'Nada mais para desfazer nesta parede. O resto se desfaz na planta.';
// O aviso da largura estimada (a faixa da vista).
const AVISO_ESTIMADA = 'A largura desta parede ainda é estimada. Confira na planta.';

// Dois toques de dedo que se afastam sobre a vista: a pinça amplia.
async function pincaNaVista(pagina) {
  const caixa = await pagina.locator('svg.vista-da-parede').boundingBox();
  const cx = caixa.x + caixa.width / 2;
  const cy = caixa.y + caixa.height / 2;
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: cx - 40, y: cy },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: cx + 40, y: cy },
    { t: 'pointermove', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointermove', id: 2, tipo: 'touch', x: cx + 120, y: cy },
    { t: 'pointerup', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointerup', id: 2, tipo: 'touch', x: cx + 120, y: cy },
  ]);
}

const servidor = await servir();
const base = `http://127.0.0.1:${servidor.address().port}/`;
const navegador = await chromium.launch({ headless: true, args: ARGS_WEBGPU });

// As cotas da vista, na ordem da lista, com o que o teste confere: o que medem, o valor, se é palpite (cinza) e
// onde a linha está (para ordenar a corrente da esquerda para a direita).
async function cotasDaVista(pagina) {
  return pagina.$$eval('section.vista-parede g.cotas g.cota', (els) =>
    els.map((e) => {
      const texto = e.querySelector('text.cota-valor')?.textContent ?? '';
      const linha = e.querySelector('line.cota-linha').getBoundingClientRect();
      return {
        qual: e.getAttribute('data-cota'),
        texto,
        valor: Number(texto.replace(',', '.').replace(/[^0-9.-]/g, '')),
        estimada: (e.getAttribute('class') ?? '').includes('cota-estimada'),
        x: linha.left,
      };
    }),
  );
}

// Os trechos e as aberturas da corrente (faixa de baixo), da esquerda para a direita.
const correnteDe = (cotas) =>
  cotas.filter((c) => c.qual === 'trecho' || c.qual === 'abertura-largura').sort((a, b) => a.x - b.x);

// O `transform` da câmera da vista, e a escala dele.
const transformacaoDaVista = (pagina) =>
  pagina.evaluate(() => document.querySelector('svg.vista-da-parede g.camera').getAttribute('transform'));
const escalaDe = (transformacao) => Number(transformacao.replace(/matrix\(|\)/g, '').trim().split(/\s+/)[0]);

// Abre a vista da parede que fica no ponto do mundo (mm) `x`, `y`: toca, e "Detalhar parede" no painel.
async function abrirVistaEm(pagina, x, y) {
  await tocarMm(pagina, x, y);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  await semCamada(pagina);
}

// Espera a camada da passagem sumir (com movimento ela dura uns 600 ms; sem movimento nunca existe).
async function semCamada(pagina) {
  await pagina.waitForFunction(() => document.querySelector('.camada-da-passagem') === null, undefined, { timeout: 5_000 });
}

// O aviso da faixa da vista (o primeiro), ou `null`.
const avisoDaVista = (pagina) => avisoDaFolha(pagina);

// Ponto da parede por dentro da sala 4 x 3 m, longe das cotas (que ficam no meio de cada lado).
const POR_DENTRO_DA_PAREDE_DE_BAIXO = [-1850, -1470];

await bloco('1 parede: detalhar, cotas e aberturas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Parede-vista');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, -1000, -1500);
  await pagina.keyboard.press('Escape');
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 1000, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);

  await tocarMm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
  const painel = await pagina.locator('section[aria-label="Parede"]').innerText().catch(() => '');
  confere(painel.includes('Vista de dentro:'), '1. tocar a parede por dentro abre o painel com "Vista de dentro: ..."');
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section.vista-parede').count()) === 1, '1. "Detalhar parede" abre a vista de frente');
  await pagina.waitForTimeout(300);
  const titulo = await pagina.locator('p.titulo-da-vista').innerText().catch(() => '');
  confere(titulo.startsWith('Vista de dentro:'), `1. a vista mostra o título "Vista de dentro: ..." (${titulo})`);

  const cotas = await cotasDaVista(pagina);
  const largura = cotas.find((c) => c.qual === 'largura')?.valor;
  const soma = correnteDe(cotas).reduce((total, c) => total + c.valor, 0);
  confere(largura !== undefined && Math.abs(soma - largura) <= 1, `1. a corrente soma a largura (${soma} com ${largura})`);
  confere(cotas.some((c) => c.qual === 'pe-direito'), '1. há a cota do pé-direito');
  confere(cotas.filter((c) => c.qual === 'abertura-altura').length === 2, '1. porta e janela têm a cota de altura');
  confere(cotas.filter((c) => c.qual === 'abertura-peitoril').length === 1, '1. só a janela tem a cota de peitoril');
  await capturar(pagina, 'parede-1-vista.png');
});

await bloco('2 espelho: o mesmo trecho dos dois lados', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Espelho');
  await salaComDivisoria(pagina, { divisoria: true });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 0, 1000);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -40, -900);

  const ladoA = await cotasDaVista(pagina);
  const trechosA = ladoA.filter((c) => c.qual === 'trecho').sort((p, q) => p.x - q.x);
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(400);
  const ladoB = await cotasDaVista(pagina);
  const trechosB = ladoB.filter((c) => c.qual === 'trecho').sort((p, q) => p.x - q.x);
  const primeiroA = trechosA[0]?.valor;
  const ultimoB = trechosB.at(-1)?.valor;
  confere(
    primeiroA !== undefined && ultimoB !== undefined && Math.abs(primeiroA - ultimoB) <= 1,
    `2. o primeiro trecho de um lado é o último do outro (${primeiroA} e ${ultimoB})`,
  );
  const valoresA = JSON.stringify(correnteDe(ladoA).map((c) => c.valor));
  const valoresB = JSON.stringify(correnteDe(ladoB).map((c) => c.valor));
  confere(valoresA !== valoresB, `2. os dois lados têm correntes diferentes (${valoresA} e ${valoresB})`);
  await capturar(pagina, 'parede-2-espelho.png');
});

async function corpo3(contexto, erros) {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Voltar');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  const antes = await transformacaoDaCamera(pagina);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });
  await semCamada(pagina);
  confere((await transformacaoDaCamera(pagina)) === antes, '3. "Voltar para a planta" devolve a câmera da planta como estava');

  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere((await pagina.locator('section.vista-parede').count()) === 1, '3. trocar para a Planta e voltar ao Croqui mantém a vista aberta');
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });
  await semCamada(pagina);

  // (a) Ampliada, trocar de aba e voltar: a câmera é a mesma.
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const enquadrada = await transformacaoDaVista(pagina);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(200);
  const ampliada = await transformacaoDaVista(pagina);
  confere(escalaDe(ampliada) > escalaDe(enquadrada), `3a. a pinça amplia a vista antes de trocar de aba (${escalaDe(enquadrada)} para ${escalaDe(ampliada)})`);
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await transformacaoDaVista(pagina)) === ampliada,
    '3a. ampliar, trocar para a Planta e voltar ao Croqui mantém a câmera ampliada',
  );
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });
  await semCamada(pagina);

  // (b) "Ajustar" depois de ampliar, trocar de aba e voltar: a câmera é a do enquadramento, não a ampliada.
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const enquadradaB = await transformacaoDaVista(pagina);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(200);
  const ampliadaB = await transformacaoDaVista(pagina);
  confere(ampliadaB !== enquadradaB, '3b. a pinça muda a câmera antes de "Ajustar"');
  await ajustarVista(pagina);
  await pagina.waitForTimeout(300);
  confere((await transformacaoDaVista(pagina)) === enquadradaB, '3b. "Ajustar" volta ao enquadramento');
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await transformacaoDaVista(pagina)) === enquadradaB,
    '3b. "Ajustar", trocar de aba e voltar: a câmera é a do enquadramento, não a ampliada',
  );
}
await bloco('3 voltar para a planta e trocar de aba', corpo3);
await bloco('3 voltar para a planta e trocar de aba (com movimento)', corpo3, { movimento: true });

// (c) Numa sala com divisória, "Ver do outro lado" mostra de novo o aviso de largura estimada: o primeiro sai
// antes (6 s), então o que aparece depois é um aviso novo.
await bloco('3c ver do outro lado mostra o aviso de novo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aviso do outro lado');
  await salaComDivisoria(pagina, { divisoria: true });
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -40, -900);
  await pagina.waitForTimeout(300);
  const primeiro = (await avisoDaVista(pagina)) ?? '';
  confere(primeiro.includes(AVISO_ESTIMADA), `3c. a divisória mostra o aviso de largura estimada ao abrir (${primeiro})`);
  await pagina.waitForTimeout(7_000);
  confere(!((await avisoDaVista(pagina)) ?? '').includes(AVISO_ESTIMADA), '3c. o primeiro aviso sai depois de 6 s');
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(300);
  const depois = (await avisoDaVista(pagina)) ?? '';
  confere(depois.includes(AVISO_ESTIMADA), `3c. "Ver do outro lado" mostra de novo o aviso de largura estimada (${depois})`);
});

await bloco('4 desfazer na vista tem limite', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Limite');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const antes = await exportarProjeto(pagina);
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const aviso = (await avisoDaVista(pagina)) ?? '';
  confere(aviso.includes('Nada mais para desfazer nesta parede. O resto se desfaz na planta.'), `4. "Desfazer" sem mudança depois de abrir mostra o limite (${aviso})`);
  const depois = await exportarProjeto(pagina);
  confere(isDeepStrictEqual(antes, depois), '4. o limite não muda a planta');
});

await bloco('5 largura estimada e travada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Estimada');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const aviso = (await avisoDaVista(pagina)) ?? '';
  confere(aviso.includes('A largura desta parede ainda é estimada. Confira na planta.'), `5. a largura estimada mostra o aviso (${aviso})`);
  const cinza = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura');
  confere(cinza?.estimada === true, '5. a cota da largura sai cinza');

  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('svg.folha', { timeout: 5_000 });
  // A cota da parede de baixo (4000 mm, com as décimas do desenho) é a que está mais embaixo na folha.
  let caixa = null;
  for (const texto of await pagina.locator('g.cotas g.cota text.cota-valor').filter({ hasText: /^(399\d|400\d)$/ }).all()) {
    const b = await texto.boundingBox();
    if (b && (!caixa || b.y > caixa.y)) caixa = b;
  }
  if (!caixa) throw new Error('a cota da parede de baixo (399x ou 400x mm) não está na folha');
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);

  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const aviso2 = (await avisoDaVista(pagina)) ?? '';
  confere(!aviso2.includes('ainda é estimada'), `5. com a medida travada, o aviso some (${aviso2})`);
  const cheia = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura');
  confere(cheia?.estimada === false, '5. com a medida travada, a cota sai em cor cheia');
});

await bloco('6 gestos da vista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Gestos');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const inicial = await transformacaoDaVista(pagina);
  const caixa = await pagina.locator('svg.vista-da-parede').boundingBox();
  const cx = caixa.x + caixa.width / 2;
  const cy = caixa.y + caixa.height / 2;

  await enviar(pagina, arrastePx(1, 'touch', [cx, cy], [cx + 120, cy + 60]));
  await enviar(pagina, [{ t: 'pointerup', id: 1, tipo: 'touch', x: cx + 120, y: cy + 60 }]);
  const arrastada = await transformacaoDaVista(pagina);
  confere(arrastada !== inicial, '6. um dedo arrasta a câmera da vista');

  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x: cx - 40, y: cy },
    { t: 'pointerdown', id: 2, tipo: 'touch', x: cx + 40, y: cy },
    { t: 'pointermove', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointermove', id: 2, tipo: 'touch', x: cx + 120, y: cy },
    { t: 'pointerup', id: 1, tipo: 'touch', x: cx - 120, y: cy },
    { t: 'pointerup', id: 2, tipo: 'touch', x: cx + 120, y: cy },
  ]);
  const ampliada = await transformacaoDaVista(pagina);
  confere(escalaDe(ampliada) > escalaDe(arrastada), '6. a pinça amplia a vista');

  const paredesAntes = Object.keys((await exportarProjeto(pagina)).paredes).length;
  await enviar(pagina, arrastePx(3, 'pen', [cx, cy], [cx + 200, cy + 100]));
  await enviar(pagina, [{ t: 'pointerup', id: 3, tipo: 'pen', x: cx + 200, y: cy + 100 }]);
  await pagina.waitForTimeout(200);
  const paredesDepois = Object.keys((await exportarProjeto(pagina)).paredes).length;
  confere(paredesAntes === paredesDepois, `6. a caneta não cria parede na vista (${paredesAntes} e ${paredesDepois})`);

  await ajustarVista(pagina);
  await pagina.waitForTimeout(200);
  confere((await transformacaoDaVista(pagina)) === inicial, '6. "Ajustar" volta ao enquadramento da abertura');
});

async function ajustarVista(pagina) {
  await pagina.locator('section.vista-parede').getByRole('button', { name: 'Ajustar', exact: true }).click();
}

await bloco('7 layout nas duas orientações', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  // Porta a 97 mm do canto (o trecho até ela não cabe na linha e sai com chamada) e uma janela no meio.
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1519, -1500);
  await pagina.keyboard.press('Escape');
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 0, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  for (const [largura, altura, captura] of [
    [1180, 820, 'parede-7-paisagem.png'],
    [820, 1180, 'parede-7-retrato.png'],
  ]) {
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    const cotas = await cotasDaVista(pagina);
    const medidas = await pagina.evaluate(() => {
      const svg = document.querySelector('svg.vista-da-parede');
      const f = svg.getBoundingClientRect();
      const cam = svg.querySelector('g.camera').getAttribute('transform').replace(/matrix\(|\)/g, '').trim().split(/\s+/).map(Number);
      const mini = document.querySelector('svg.miniatura-da-parede')?.getBoundingClientRect();
      const textos = [...svg.querySelectorAll('text.cota-valor')].map((t) => {
        const r = t.getBoundingClientRect();
        return { l: r.left, r: r.right, t: r.top, b: r.bottom };
      });
      return {
        folha: { l: f.left, r: f.right, t: f.top, b: f.bottom },
        escala: cam[0],
        ex: cam[4],
        fy: cam[5],
        mini: mini ? { l: mini.left, r: mini.right, t: mini.top, b: mini.bottom } : null,
        textos,
        semRolagem: document.documentElement.scrollWidth <= window.innerWidth + 1,
      };
    });
    const largura_mm = cotas.find((c) => c.qual === 'largura')?.valor ?? 4000;
    const altura_mm = cotas.find((c) => c.qual === 'pe-direito')?.valor ?? 2700;
    // A parede na tela: x de 0 a largura, z de 0 a altura (o desenho tem Y para baixo: y = -z).
    const parede = {
      l: medidas.folha.l + medidas.ex,
      r: medidas.folha.l + medidas.ex + medidas.escala * largura_mm,
      t: medidas.folha.t + medidas.fy - medidas.escala * altura_mm,
      b: medidas.folha.t + medidas.fy,
    };
    if (medidas.mini) {
      const m = medidas.mini;
      const cruza = m.l < parede.r && m.r > parede.l && m.t < parede.b && m.b > parede.t;
      confere(!cruza, `7. ${largura}x${altura}: nada da parede debaixo da miniatura`);
    } else {
      confere(false, `7. ${largura}x${altura}: a miniatura está na tela`);
    }
    const fora = medidas.textos.filter(
      (t) => t.l < medidas.folha.l - 1 || t.r > medidas.folha.r + 1 || t.t < medidas.folha.t - 1 || t.b > medidas.folha.b + 1,
    );
    confere(fora.length === 0 && medidas.textos.length > 0, `7. ${largura}x${altura}: todos os textos de cota dentro da folha (${fora.length} fora de ${medidas.textos.length})`);
    confere(medidas.semRolagem, `7. ${largura}x${altura}: sem rolagem lateral`);
    const chamadas = await pagina.locator('section.vista-parede line.cota-chamada').count();
    confere(chamadas > 0, `7. ${largura}x${altura}: há cotas com chamada (${chamadas})`);
    await capturar(pagina, captura);
  }
});

await bloco('8 obra com móveis, sem nível', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('obra.axarq', await readFile(OBRA))]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina
    .locator('article.projeto', { has: pagina.locator('h3:text-is("obra")') })
    .getByRole('button', { name: /^Abrir/ })
    .click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  // Uma parede com abertura, tocada num trecho sem abertura.
  const projeto = await exportarProjeto(pagina);
  await clicarAba(pagina, 'Croqui');
  const aberturas = Object.values(projeto.aberturas);
  const comAbertura = aberturas[0] ? projeto.paredes[aberturas[0].parede] : null;
  const abertura = aberturas[0];
  if (!comAbertura) {
    confere(false, '8. a obra tem uma parede com abertura');
  } else {
    const { inicio, fim } = comAbertura;
    const comprimento = Math.hypot(fim.x - inicio.x, fim.y - inicio.y);
    const fracao = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9].find((f) => {
      const s = f * comprimento;
      return Math.abs(s - (abertura.posicao + abertura.largura / 2)) > abertura.largura / 2 + 200;
    });
    if (fracao === undefined) {
      confere(false, '8. a parede da obra tem trecho livre para tocar');
    } else {
      const x = inicio.x + (fim.x - inicio.x) * fracao;
      const y = inicio.y + (fim.y - inicio.y) * fracao;
      await tocarMm(pagina, x, y);
      await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 }).catch(() => {});
      await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
      await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
      confere((await pagina.locator('section.vista-parede').count()) === 1, '8. a parede da obra com abertura abre a vista');
      const titulo = await pagina.locator('p.titulo-da-vista').innerText().catch(() => '');
      confere(titulo.length > 0, `8. a vista tem título (${titulo})`);
      const cotas = await cotasDaVista(pagina);
      confere(cotas.length > 0, `8. a vista tem cotas (${cotas.length})`);
      const formas = await pagina.getAttribute('image.desenho-da-parede', 'data-formas').catch(() => null);
      confere(formas !== null && Number(formas) > 0, `8. o desenho da parede tem formas (${formas})`);
      await capturar(pagina, 'parede-8-obra.png');
    }
  }
});

await bloco('9 parede que saiu do desenho', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Saiu');
  await salaComDivisoria(pagina, { divisoria: true });
  // Desfaz a divisória: a parede de baixo volta inteira.
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  // Refazer põe a divisória de volta: a parede que a vista mostra foi dividida e já não é a mesma.
  await botaoDaVista(pagina, /^Refazer/).click();
  await esperarTexto(pagina, 'Esta parede saiu do desenho. Voltamos para a planta.', 10_000).catch(() => {});
  await pagina.waitForTimeout(300);
  const faixa = await textoDaFaixa(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 0 && faixa.includes('Esta parede saiu do desenho. Voltamos para a planta.'),
    `9. "Refazer" leva à planta com "Esta parede saiu do desenho. Voltamos para a planta." (${faixa})`,
  );
});

await bloco('10 desfazer dentro da vista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Limite na vista');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await tracar(pagina, SOLTA, { id: 2 });
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  const n0 = await contarParedes(pagina);
  await botaoDaVista(pagina, /^Refazer/).click();
  await pagina.waitForTimeout(300);
  const n1 = await contarParedes(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && n1 === n0 + 1,
    `10. "Refazer" traz a solta e a vista continua (${n0} e ${n1} paredes)`,
  );
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n2 = await contarParedes(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && n2 === n0,
    `10. "Desfazer" tira a solta e a vista continua (${n2} paredes)`,
  );
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n3 = await contarParedes(pagina);
  const aviso = await textoDaFaixa(pagina);
  confere(aviso.includes(MSG_LIMITE) && n3 === n2, `10. "Desfazer" de novo mostra o limite e não muda a contagem (${n3} paredes, ${aviso})`);
});

await bloco('11 desfazer dentro da vista, com o outro lado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Outro lado na vista');
  await salaComDivisoria(pagina, { divisoria: true });
  await tracar(pagina, SOLTA, { id: 3 });
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(200);
  // A divisória, do lado esquerdo; "Ver do outro lado" no meio.
  await abrirVistaEm(pagina, -40, -900);
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(300);
  const n0 = await contarParedes(pagina);
  await botaoDaVista(pagina, /^Refazer/).click();
  await pagina.waitForTimeout(300);
  const n1 = await contarParedes(pagina);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && n1 === n0 + 1,
    `11. "Refazer" traz a solta e a vista do outro lado continua (${n0} e ${n1} paredes)`,
  );
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n2 = await contarParedes(pagina);
  await botaoDaVista(pagina, /^Desfazer/).click();
  await pagina.waitForTimeout(300);
  const n3 = await contarParedes(pagina);
  const aviso = await textoDaFaixa(pagina);
  confere(
    n2 === n0 && aviso.includes(MSG_LIMITE) && n3 === n2,
    `11. "Desfazer" tira a solta, e o de novo mostra o limite sem mudar a contagem (${n2} e ${n3}, ${aviso})`,
  );
});

await bloco('12 a câmera sobrevive a Salvar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Camera');
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  // O aviso da abertura (a largura estimada) sai em 6 s; só então a pessoa mexe e salva.
  await pagina.waitForTimeout(7_000);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(200);
  const ampliada = await transformacaoDaVista(pagina);
  await botaoDaVista(pagina, /^Salvar/).click();
  await pagina.waitForTimeout(800);
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await transformacaoDaVista(pagina)) === ampliada,
    '12. "Salvar" mantém a vista aberta e a câmera ampliada',
  );
  const aviso = await textoDaFaixa(pagina);
  confere(!aviso.includes('ainda é estimada'), `12. o aviso da abertura não repete depois de "Salvar" (${aviso})`);
});

await bloco('13 parede solta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Solta');
  await tracar(pagina, SOLTA);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, 5750, 0);
  await pagina.waitForTimeout(300);
  const titulo = await pagina.locator('p.titulo-da-vista').innerText().catch(() => '');
  confere(titulo === 'Parede solta', `13. o título da solta é "Parede solta" (${titulo})`);
  const aviso = await textoDaFaixa(pagina);
  confere(
    aviso.includes('Parede solta: as medidas até as pontas vão pelo eixo da parede, não pela face.'),
    `13. a faixa diz que a medida vai pelo eixo (${aviso})`,
  );
  const textos = await pagina.$$eval('section.vista-parede text.cota-valor', (els) => els.map((e) => e.textContent));
  confere(textos.some((t) => t.includes('eixo')), `13. a cota da largura leva "eixo" (${textos.join(' | ')})`);
  const cinza = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura');
  confere(cinza?.estimada === true, '13. a cota da solta sai cinza');
  await capturar(pagina, 'parede-13-solta.png');
});

// ---- Blocos 14 a 23: corrigir na vista (P2b). Os ajudantes ficam aqui, antes do primeiro bloco que os usa. ----

// O ponto da tela de (x, z) na parede, em mm: x a partir do canto esquerdo visto de dentro, z do piso.
async function naVista(pagina, x, z) {
  return pagina.evaluate(
    ([px, pz]) => {
      const svg = document.querySelector('svg.vista-da-parede');
      const r = svg.getBoundingClientRect();
      const [a, , , , e, f] = svg
        .querySelector('g.camera')
        .getAttribute('transform')
        .replace(/matrix\(|\)/g, '')
        .trim()
        .split(/\s+/)
        .map(Number);
      return [r.left + e + a * px, r.top + f - a * pz];
    },
    [x, z],
  );
}

// As cotas de um tipo na vista, da esquerda para a direita: o valor e o centro do texto na tela.
async function cotasDe(pagina, qual) {
  const lista = await pagina.$$eval(`section.vista-parede g.cotas g.cota[data-cota="${qual}"] text.cota-valor`, (els) =>
    els.map((e) => {
      const r = e.getBoundingClientRect();
      return { texto: e.textContent, x: r.left + r.width / 2, y: r.top + r.height / 2 };
    }),
  );
  return lista
    .map((c) => ({ ...c, valor: Number(c.texto.replace(',', '.').replace(/[^0-9.-]/g, '')) }))
    .sort((a, b) => a.x - b.x);
}

// Toca no centro do texto de uma cota (a de número `ordem`, da esquerda para a direita).
async function tocarCota(pagina, qual, ordem = 0) {
  const cota = (await cotasDe(pagina, qual))[ordem];
  if (!cota) throw new Error(`não há a cota "${qual}" de número ${ordem} na vista`);
  await tocarPx(pagina, cota.x, cota.y);
}

// Toca no meio do corpo da primeira abertura da vista (a distância, a largura e a altura vêm das cotas).
async function tocarCorpoDaAbertura(pagina) {
  const d = (await cotasDe(pagina, 'trecho'))[0].valor;
  const l = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  const p = (await cotasDe(pagina, 'abertura-peitoril'))[0]?.valor ?? 0;
  const h = (await cotasDe(pagina, 'abertura-altura'))[0].valor;
  const [x, y] = await naVista(pagina, d + l / 2, p + h / 2);
  await tocarPx(pagina, x, y);
}

const painelDaVista = (pagina) => pagina.locator('section.painel-croqui');
const campoDoPainel = (pagina, nome) =>
  painelDaVista(pagina).locator('button.campo-medida').filter({ hasText: `${nome} (mm)` });
const botaoDoPainel = (pagina, nome) => painelDaVista(pagina).getByRole('button', { name: nome, exact: true });
const tituloDoPainel = (pagina) => painelDaVista(pagina).locator('.painel-titulo').innerText().catch(() => '');
const campoAtivo = (pagina) => painelDaVista(pagina).locator('button.campo-medida.ativo span').innerText().catch(() => '');
const valorDoCampo = (pagina, nome) => campoDoPainel(pagina, nome).locator('strong').innerText();
const erroDoPainel = (pagina) => painelDaVista(pagina).locator('.painel-erro').innerText().catch(() => '');
const textoDoPainel = (pagina) => painelDaVista(pagina).innerText().catch(() => '');
const fraseDoPainel = (pagina) => painelDaVista(pagina).locator('.painel-frase').innerText().catch(() => '');

async function esperarPainel(pagina) {
  await pagina.waitForSelector('section.painel-croqui', { timeout: 5_000 });
}

// `true` se o painel fecha (ou já estava fechado) em até 3 s.
async function painelSumiu(pagina) {
  return pagina
    .waitForSelector('section.painel-croqui', { state: 'detached', timeout: 3_000 })
    .then(() => true, () => false);
}

// Tocar num campo confirma a medida dele; com todas tocadas, "Confirmar" tira a marca e fecha.
async function conferirCampos(pagina, nomes) {
  for (const nome of nomes) await campoDoPainel(pagina, nome).click();
}

// As marcas "A DEFINIR" da primeira abertura do projeto exportado (os nomes, em ordem).
const marcasDaAbertura = (projeto) =>
  (Object.values(projeto.aberturas)[0]?.etiquetas ?? []).map((id) => projeto.etiquetas?.[id]?.nome ?? '').sort();

// Sala retangular (sem divisória), uma porta ou janela tocada na parede de baixo em `x` mm, e a vista aberta por dentro.
async function salaComAbertura(pagina, nome, x) {
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, nome).click();
  await tocarMm(pagina, x, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  await pagina.waitForTimeout(300);
}

async function corpo14(contexto, erros) {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Corrigir porta');
  await salaComAbertura(pagina, 'Porta', -1519);
  const antes = (await cotasDe(pagina, 'trecho'))[0].valor;
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Porta', `14. o painel é "Porta" (${await tituloDoPainel(pagina)})`);
  confere((await campoAtivo(pagina)).includes('Do canto esquerdo'), '14. "Do canto esquerdo" está ativo');
  await digitarNoTeclado(pagina, '1000');
  await capturar(pagina, 'parede-14-porta.png');
  await botaoDoPainel(pagina, 'Confirmar').click();
  // A porta nasce "A DEFINIR": com a largura e a altura por tocar, "Confirmar" aplica o 1000 e o painel fica.
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1, '14. "Confirmar" com medidas por tocar mantém o painel aberto');
  confere(
    (await textoDoPainel(pagina)).includes('Toque em cada medida para confirmar. Falta: largura, altura.'),
    '14. o painel diz o que falta',
  );
  confere(
    (await botaoDoPainel(pagina, 'Fechar').count()) === 1 && (await botaoDoPainel(pagina, 'Cancelar').count()) === 0,
    '14. o painel tem "Fechar" e não tem "Cancelar"',
  );
  await botaoDoPainel(pagina, 'Fechar').click();
  confere(await painelSumiu(pagina), '14. "Fechar" fecha o painel');
  const trecho = (await cotasDe(pagina, 'trecho'))[0].valor;
  confere(Math.abs(trecho - 1000) <= 1, `14. a cota do canto esquerdo passa a 1000 (${trecho})`);
  const cotas = await cotasDaVista(pagina);
  const largura = cotas.find((c) => c.qual === 'largura')?.valor ?? NaN;
  const soma = correnteDe(cotas).reduce((s, c) => s + c.valor, 0);
  confere(Math.abs(soma - largura) <= 1, `14. a corrente soma a largura (${soma} de ${largura})`);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  const volta = (await cotasDe(pagina, 'trecho'))[0].valor;
  confere(Math.abs(volta - antes) <= 1, `14. "Desfazer" volta ao valor de antes (${volta} de ${antes})`);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(((await avisoDaVista(pagina)) ?? '').includes(MSG_LIMITE), '14. um segundo "Desfazer" mostra o limite (era uma mudança só)');
  const depois = (await cotasDe(pagina, 'trecho'))[0].valor;
  confere(Math.abs(depois - antes) <= 1, `14. o limite não muda a porta (${depois} de ${antes})`);
}
await bloco('14 corrigir a porta', corpo14);
await bloco('14 corrigir a porta (com movimento)', corpo14, { movimento: true });

await bloco('15 largura e altura juntas pelo corpo da porta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Corpo da porta');
  await salaComAbertura(pagina, 'Porta', -1519);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Porta', `15. tocar no corpo abre "Porta" (${await tituloDoPainel(pagina)})`);
  await digitarNoTeclado(pagina, '500');
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await campoDoPainel(pagina, 'Altura').click();
  await digitarNoTeclado(pagina, '2000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '15. "Confirmar" fecha o painel');
  const dist = (await cotasDe(pagina, 'trecho'))[0]?.valor ?? NaN;
  const larg = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  const alt = (await cotasDe(pagina, 'abertura-altura'))[0]?.valor ?? NaN;
  confere(Math.abs(dist - 500) <= 1, `15. na vista, a distância é 500 (${dist})`);
  confere(Math.abs(larg - 900) <= 1, `15. na vista, a largura é 900 (${larg})`);
  confere(Math.abs(alt - 2000) <= 1, `15. na vista, a altura é 2000 (${alt})`);
  const projeto = await exportarProjeto(pagina);
  confere(marcasDaAbertura(projeto).length === 0, '15. com as três medidas digitadas, a porta perde a marca');
  const aberturas = Object.values(projeto.aberturas ?? {});
  const ab = aberturas[0];
  confere(aberturas.length === 1, `15. o projeto tem uma abertura (${aberturas.length})`);
  confere(ab && Math.abs(ab.largura - 900) <= 1, `15. no projeto, a largura é 900 (${ab?.largura})`);
  confere(ab && Math.abs(ab.altura - 2000) <= 1, `15. no projeto, a altura é 2000 (${ab?.altura})`);
  // `posicao` conta a partir do `inicio` da parede, que pode ser a ponta direita vista de dentro: então são 500 mm
  // do canto esquerdo da vista, ou o comprimento da parede menos 500 e menos 900.
  const parede = ab ? projeto.paredes?.[ab.parede] : undefined;
  const comprimento = parede ? Math.hypot(parede.fim.x - parede.inicio.x, parede.fim.y - parede.inicio.y) : NaN;
  const esperadas = [500, comprimento - 500 - 900];
  confere(
    esperadas.some((v) => Math.abs(ab?.posicao - v) <= 1),
    `15. no projeto, a distância (posicao ${ab?.posicao}) bate com 500 mm da esquerda da vista (parede de ${comprimento} mm)`,
  );
});

await bloco('16 pelo canto direito', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Canto direito');
  // A largura da sala é estimada (não foi travada na planta): o canto direito não aceita.
  await salaComAbertura(pagina, 'Porta', -1519);
  const trechos = await cotasDe(pagina, 'trecho');
  await tocarCota(pagina, 'trecho', trechos.length - 1);
  await esperarPainel(pagina);
  confere((await campoAtivo(pagina)).includes('Do canto direito'), '16. "Do canto direito" está ativo');
  confere(
    (await textoDoPainel(pagina)).includes('Confira a largura desta parede na planta antes de medir pelo canto direito.'),
    '16. a frase da largura aparece',
  );
  confere((await botaoDoPainel(pagina, 'Ir para a planta').count()) === 1, '16. "Ir para a planta" aparece');
  confere((await painelDaVista(pagina).locator('.teclado-medida').count()) === 0, '16. sem teclado');
  const antes = await valorDoCampo(pagina, 'Do canto direito');
  await pagina.keyboard.press('7');
  await pagina.waitForTimeout(200);
  confere(
    (await valorDoCampo(pagina, 'Do canto direito')) === antes && (await painelDaVista(pagina).count()) === 1,
    '16. digitar no teclado físico não muda o canto direito',
  );
  await capturar(pagina, 'parede-16-canto-direito.png');
  await botaoDoPainel(pagina, 'Ir para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  confere(true, '16. "Ir para a planta" volta à planta');

  // Depois de conferir a largura na planta (como no bloco 5): trava a medida da parede de baixo.
  let caixa = null;
  for (const texto of await pagina.locator('g.cotas g.cota text.cota-valor').filter({ hasText: /^(399\d|400\d)$/ }).all()) {
    const b = await texto.boundingBox();
    if (b && (!caixa || b.y > caixa.y)) caixa = b;
  }
  if (!caixa) throw new Error('a cota da parede de baixo (399x ou 400x mm) não está na folha');
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  await pagina.waitForTimeout(300);

  const direito = await cotasDe(pagina, 'trecho');
  await tocarCota(pagina, 'trecho', direito.length - 1);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '700');
  await conferirCampos(pagina, ['Largura', 'Altura']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '16. com a largura travada, "Confirmar" fecha o painel');
  const trechoDireito = (await cotasDe(pagina, 'trecho')).at(-1)?.valor ?? NaN;
  confere(Math.abs(trechoDireito - 700) <= 1, `16. o trecho direito mostra 700 (${trechoDireito})`);
});

await bloco('17 não cabe', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Não cabe');
  await salaComAbertura(pagina, 'Porta', -1519);
  const antes = await exportarProjeto(pagina);
  // 3400 mm: o centro da porta (3400 + 400) fica dentro da face, mas a porta sai pela ponta: não cabe.
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '3400');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const erro = await erroDoPainel(pagina);
  confere(erro.includes('não cabe') && erro.includes('canto esquerdo'), `17. o erro diz que não cabe, pelo canto esquerdo (${erro})`);
  confere((await painelDaVista(pagina).count()) === 1, '17. o painel fica aberto');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '17. "Cancelar" fecha o painel');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '17. o projeto exportado não muda');
  // 3900 mm, à parte: a distância sai da faixa da parede, e a frase diz a faixa.
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '3900');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere((await erroDoPainel(pagina)).includes('A distância precisa estar entre 0 e'), '17. 3900 diz a faixa da distância');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '17. "Cancelar" fecha o painel (3900)');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '17. o projeto exportado não muda (3900)');
});

await bloco('18 pé-direito', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Pé-direito');
  await salaComAbertura(pagina, 'Porta', -1519);
  await tocarCota(pagina, 'pe-direito', 0);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Pé-direito', `18. o painel é "Pé-direito" (${await tituloDoPainel(pagina)})`);
  confere((await painelDaVista(pagina).getAttribute('aria-label')) === 'Pé-direito do cômodo', '18. o diálogo é "Pé-direito do cômodo"');
  await digitarNoTeclado(pagina, '2600');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '18. "Confirmar" fecha o painel');
  const cota = (await cotasDaVista(pagina)).find((c) => c.qual === 'pe-direito');
  confere(Math.abs((cota?.valor ?? NaN) - 2600) <= 1 && cota?.estimada === false, `18. a cota vira 2600 em cor cheia (${cota?.valor}, estimada=${cota?.estimada})`);
  const faixa = await textoDaFaixa(pagina);
  confere(faixa.includes('Pé-direito do cômodo: 2600 mm. 4 paredes acompanharam.'), `18. a faixa diz que 4 paredes acompanharam (${faixa})`);
  const projeto = await exportarProjeto(pagina);
  confere(Object.values(projeto.comodos ?? {}).some((c) => c.pe_direito === 2600), '18. o cômodo no projeto tem pé-direito 2600');
  const paredes = Object.values(projeto.paredes ?? {});
  confere(paredes.length === 4 && paredes.every((p) => p.altura === 2600), `18. as 4 paredes têm altura 2600 (${paredes.map((p) => p.altura).join(', ')})`);

  // 1500 com a porta de 2100: não dá, e nada muda.
  await tocarCota(pagina, 'pe-direito', 0);
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Limpar').click();
  await digitarNoTeclado(pagina, '1500');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const erro = await erroDoPainel(pagina);
  confere(erro.includes('Não dá para usar o pé-direito'), `18. 1500 com a porta de 2100 dá o erro de pé-direito (${erro})`);
  await capturar(pagina, 'parede-18-pe-direito.png');
  await botaoDoPainel(pagina, 'Cancelar').click();
  const depois = await exportarProjeto(pagina);
  confere(isDeepStrictEqual(projeto, depois), '18. o erro não muda o projeto');
});

await bloco('19 explicações e fechar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Explicações');
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1519, -1500);
  await pagina.keyboard.press('Escape');
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 0, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  await pagina.waitForTimeout(300);

  await tocarCota(pagina, 'largura');
  await esperarPainel(pagina);
  confere((await fraseDoPainel(pagina)) === 'A largura da parede se corrige na planta.', `19. a largura diz que se corrige na planta (${await fraseDoPainel(pagina)})`);
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '19. Esc fecha a explicação');

  const entre = await cotasDe(pagina, 'trecho');
  await tocarCota(pagina, 'trecho', 1);
  await esperarPainel(pagina);
  confere((await fraseDoPainel(pagina)).includes('Medida calculada.'), `19. entre duas aberturas, "Medida calculada." (${await fraseDoPainel(pagina)})`);
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '19. Esc fecha a medida calculada');
  confere(entre.length >= 2, '19. há um trecho entre as duas aberturas');

  await tocarCota(pagina, 'largura');
  await esperarPainel(pagina);
  const [vx, vy] = await naVista(pagina, 1000, 2600);
  await tocarPx(pagina, vx, vy);
  confere(await painelSumiu(pagina), '19. tocar no vazio da folha fecha o painel');

  // "Desfazer" com o painel aberto: primeiro uma mudança, depois o painel aberto e o "Desfazer".
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '600');
  // O trecho 0 abre a janela, não a porta (o painel diz "Janela"): ela tem peitoril "A DEFINIR", e o "Confirmar"
  // só fecha com as três medidas tocadas.
  await conferirCampos(pagina, ['Largura', 'Altura', 'Peitoril']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '19. "Confirmar" com 600 fecha o painel');
  await tocarCota(pagina, 'largura');
  await esperarPainel(pagina);
  await botaoDaVista(pagina, 'Desfazer').click();
  confere(await painelSumiu(pagina), '19. "Desfazer" com o painel aberto fecha o painel');

  // "Ver do outro lado" só existe na parede que tem outro lado (a de uma divisória, como no bloco 3c).
  const outra = await paginaNova(contexto, erros);
  await novoProjeto(outra, 'Outro lado');
  await salaComDivisoria(outra, { divisoria: true });
  await outra.waitForTimeout(200);
  await abrirVistaEm(outra, -40, -900);
  await outra.waitForTimeout(300);
  await tocarCota(outra, 'largura');
  await esperarPainel(outra);
  const verDoOutro = outra.locator('section.vista-parede').getByRole('button', { name: 'Ver do outro lado', exact: true });
  confere((await verDoOutro.count()) === 1, '19. a parede com outro lado mostra "Ver do outro lado" na barra');
  await verDoOutro.click();
  confere(await painelSumiu(outra), '19. "Ver do outro lado" fecha o painel');
});

await bloco('20 janela e gestos', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Janela e gestos');
  await salaComAbertura(pagina, 'Janela', 0);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Janela', `20. tocar no corpo abre "Janela" (${await tituloDoPainel(pagina)})`);
  await campoDoPainel(pagina, 'Peitoril').click();
  await digitarNoTeclado(pagina, '1100');
  await conferirCampos(pagina, ['Do canto esquerdo', 'Largura', 'Altura']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '20. "Confirmar" fecha o painel');
  const pei = (await cotasDe(pagina, 'abertura-peitoril'))[0]?.valor ?? NaN;
  confere(Math.abs(pei - 1100) <= 1, `20. o peitoril da janela vira 1100 (${pei})`);
  const projeto = await exportarProjeto(pagina);
  confere(Object.values(projeto.aberturas ?? {}).some((a) => Math.abs(a.peitoril - 1100) <= 1), '20. o projeto tem o peitoril 1100');

  // Com o painel aberto, um dedo arrasta a câmera e o painel continua.
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  const camaraAntes = await transformacaoDaVista(pagina);
  const caixa = await pagina.locator('svg.vista-da-parede').boundingBox();
  const de = [caixa.x + 60, caixa.y + 60];
  const ate = [de[0] + 150, de[1] + 60];
  await enviar(pagina, [...arrastePx(1, 'touch', de, ate), { t: 'pointerup', id: 1, tipo: 'touch', x: ate[0], y: ate[1] }]);
  await pagina.waitForTimeout(200);
  confere((await transformacaoDaVista(pagina)) !== camaraAntes, '20. um dedo arrasta a câmera com o painel aberto');
  confere((await painelDaVista(pagina).count()) === 1, '20. o painel continua aberto depois do arrasto');
  await capturar(pagina, 'parede-20-janela.png');
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '20. Esc fecha o painel da janela');

  // A caneta também abre o painel com um toque.
  const cota = (await cotasDe(pagina, 'abertura-largura'))[0];
  await tocarPx(pagina, cota.x, cota.y, 'pen');
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1, '20. a caneta abre o painel com um toque');
});

await bloco('21 layout com o painel e o erro de não cabe', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout do painel');
  await salaComAbertura(pagina, 'Janela', 0);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '3000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const erro = await erroDoPainel(pagina);
  confere(erro.includes('não cabe') && erro.includes('canto esquerdo'), `21. o erro "não cabe", com a frase longa, aparece (${erro})`);
  for (const [largura, altura, captura] of [
    [1180, 820, 'parede-21-paisagem.png'],
    [820, 1180, 'parede-21-retrato.png'],
  ]) {
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    const folha = await pagina.locator('section.vista-parede .folha-caixa').boundingBox();
    // Deitado, o painel tem coluna própria à direita da folha: vale a janela, e ele não cruza a folha. Em pé, fica sobre ela.
    const deitado = largura > altura;
    const limite = deitado ? { x: 0, y: 0, width: largura, height: altura } : folha;
    const painel = await painelDaVista(pagina).boundingBox();
    const confirmar = await botaoDoPainel(pagina, 'Confirmar').boundingBox();
    const abertura = await pagina.locator('section.vista-parede rect.item-selecionado').boundingBox();
    const rolagem = await pagina.evaluate(() => {
      const m = document.querySelector('section.painel-croqui .painel-miolo');
      return m ? { sh: m.scrollHeight, ch: m.clientHeight } : null;
    });
    const dentro = (a, b) =>
      Boolean(a && b) &&
      a.x >= b.x - 1 &&
      a.y >= b.y - 1 &&
      a.x + a.width <= b.x + b.width + 1 &&
      a.y + a.height <= b.y + b.height + 1;
    confere(dentro(painel, limite), `21. ${largura}x${altura}: o painel inteiro dentro ${deitado ? 'da janela' : 'da folha'}`);
    if (deitado) confere(Boolean(painel && folha) && painel.x >= folha.x + folha.width - 1, `21. ${largura}x${altura}: o painel ao lado da folha, sem cruzá-la`);
    confere(
      Boolean(confirmar) && dentro(confirmar, painel) && confirmar.y + confirmar.height <= altura,
      `21. ${largura}x${altura}: "Confirmar" visível`,
    );
    confere(
      rolagem !== null && rolagem.sh <= rolagem.ch + 1,
      `21. ${largura}x${altura}: o miolo sem rolagem (scrollHeight ${rolagem?.sh}, clientHeight ${rolagem?.ch})`,
    );
    if (largura > altura && abertura && painel) {
      const sobre = !(
        abertura.x + abertura.width <= painel.x ||
        painel.x + painel.width <= abertura.x ||
        abertura.y + abertura.height <= painel.y ||
        painel.y + painel.height <= abertura.y
      );
      confere(!sobre, `21. em paisagem, a abertura não fica debaixo do painel (abertura ${JSON.stringify(abertura)}, painel ${JSON.stringify(painel)})`);
    }
    await capturar(pagina, captura);
  }
});

await bloco('22 teclado físico', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Teclado físico');
  await salaComAbertura(pagina, 'Porta', -1519);
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  for (const tecla of ['1', '2', '3']) await pagina.keyboard.press(tecla);
  await pagina.waitForTimeout(200);
  confere((await valorDoCampo(pagina, 'Do canto esquerdo')) === '123', `22. os dígitos do teclado físico entram no campo (${await valorDoCampo(pagina, 'Do canto esquerdo')})`);
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(300);
  // Largura e altura ainda por tocar: o Enter aplica os 123 mm, e o painel fica dizendo o que falta.
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await textoDoPainel(pagina)).includes('Falta: largura, altura.'),
    '22. Enter com a medida pela metade mantém o painel e diz o que falta',
  );
  const trecho = (await cotasDe(pagina, 'trecho'))[0]?.valor ?? NaN;
  confere(Math.abs(trecho - 123) <= 1, `22. o Enter aplica 123 mm (${trecho})`);
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '22. Esc fecha o painel');
  await tocarCota(pagina, 'largura');
  await esperarPainel(pagina);
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(200);
  confere((await painelDaVista(pagina).count()) === 1, '22. Enter não fecha a explicação');
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '22. Esc fecha a explicação');
});

await bloco('23 parede solta com porta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Solta com porta');
  await tracar(pagina, SOLTA);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, 5750, 0);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, 6350, 0);
  await pagina.waitForTimeout(300);
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  confere(
    (await painelDaVista(pagina).locator('button.campo-medida').filter({ hasText: 'Do canto direito' }).count()) === 0,
    '23. a parede solta não tem "Do canto direito"',
  );
  confere(
    (await textoDoPainel(pagina)).includes('Parede solta: meça a partir da ponta esquerda.'),
    '23. o painel diz "Parede solta: meça a partir da ponta esquerda."',
  );
  await capturar(pagina, 'parede-23-solta.png');
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '23. Esc fecha o painel da porta');
  await tocarCota(pagina, 'pe-direito', 0);
  await esperarPainel(pagina);
  confere((await fraseDoPainel(pagina)) === 'Parede solta não tem pé-direito de cômodo.', `23. o pé-direito da solta explica (${await fraseDoPainel(pagina)})`);
  await pagina.keyboard.press('Escape');
});

// ---- Blocos 24 a 28: a vista não grava sem "Confirmar", só lê na outra aba, desfaz com o painel aberto, mede
// a largura e o canto direito juntos, e não se move com o tremor do dedo. ----

// Um ponto da vista sem cota e sem abertura (o vazio); `null` se não acha.
async function pontoVazioDaVista(pagina) {
  return pagina.evaluate(() => {
    const svg = document.querySelector('svg.vista-da-parede');
    const r = svg.getBoundingClientRect();
    for (let fy = 0.15; fy < 0.9; fy += 0.05) {
      for (let fx = 0.05; fx < 0.95; fx += 0.05) {
        const x = r.left + r.width * fx;
        const y = r.top + r.height * fy;
        const el = document.elementFromPoint(x, y);
        if (!el || el.closest('.painel-croqui, g.cotas, g.selecao')) continue;
        if (el === svg || el.tagName === 'image') return [x, y];
      }
    }
    return null;
  });
}

// Trava a largura da parede de baixo na planta (como o bloco 16): a cota da largura, "Aplicar" e Esc.
async function travarLargura(pagina) {
  // A parede de baixo da sala de 4000 mm: a cota é 400x, ou 399x quando o traço no celular (402 x 714) sai 6 mm menor
  // (a 51g mede 3994). Confirma a largura que a planta mostra; não digita valor.
  let caixa = null;
  for (const texto of await pagina.locator('g.cotas g.cota text.cota-valor').filter({ hasText: /^(399\d|400\d)$/ }).all()) {
    const b = await texto.boundingBox();
    if (b && (!caixa || b.y > caixa.y)) caixa = b;
  }
  if (!caixa) throw new Error('a cota da parede de baixo (399x ou 400x mm) não está na folha');
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
}

await bloco('24 nada gravado sem Confirmar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Sem confirmar');
  await salaComAbertura(pagina, 'Porta', -1519);
  const antes = await exportarProjeto(pagina);
  // "Cancelar" com 1000 digitado.
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '1000');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '24. "Cancelar" fecha o painel');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '24. "Cancelar" com 1000 digitado não grava nada');
  // Esc com 1000 digitado.
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '1000');
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '24. Esc fecha o painel');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '24. Esc com 1000 digitado não grava nada');
  // Toque no vazio com 1000 digitado: o painel fica, com 1000; depois "Cancelar".
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '1000');
  const vazio = await pontoVazioDaVista(pagina);
  confere(vazio !== null, '24. há um ponto vazio na vista');
  if (vazio) await tocarPx(pagina, vazio[0], vazio[1]);
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1, '24. o toque no vazio com 1000 digitado não fecha o painel');
  confere((await valorDoCampo(pagina, 'Do canto esquerdo')) === '1000', '24. o painel mostra 1000 depois do toque no vazio');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '24. "Cancelar" fecha o painel depois do vazio');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '24. nada gravado no fim');
});

await bloco('25 só leitura na vista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'So-leitura-parede');
  await salaComAbertura(pagina, 'Porta', -1519);
  await pagina.getByRole('button', { name: 'Salvar', exact: false }).first().click().catch(() => {});
  await pagina.waitForTimeout(500);
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("So-leitura-parede")') }).getByRole('button', { name: /^Abrir$/ }).click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await ajustar(outra);
  // A vista não abre numa aba só leitura (a planta devolve o aviso antes de abrir a parede): o toque na parede
  // mostra o aviso, e nenhum painel nem a vista aparecem.
  await tocarMm(outra, -900, -1470);
  await outra.waitForTimeout(400);
  confere((await outra.locator('section[aria-label="Parede"]').count()) === 0, '25. tocar na parede numa aba só leitura não abre o painel da parede');
  confere((await outra.locator('section.vista-parede').count()) === 0, '25. a vista não abre numa aba só leitura');
  confere((await outra.locator('section[aria-label="Corrigir medida"]').count()) === 0, '25. nenhum painel de medida abre');
  confere(((await avisoDaFolha(outra)) ?? '').includes('só leitura'), '25. o toque mostra o aviso de só leitura');
  await outra.close();
});

await bloco('26 desfazer com o painel aberto', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Voltar com painel');
  await salaComAbertura(pagina, 'Porta', -1519);
  const antes = await exportarProjeto(pagina);
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '1000');
  await conferirCampos(pagina, ['Largura', 'Altura']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '26. o 1000 aplicado fecha o painel');
  await tocarCota(pagina, 'trecho', 0);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '500');
  await botaoDaVista(pagina, 'Desfazer').click();
  confere(await painelSumiu(pagina), '26. "Desfazer" com 500 digitado fecha o painel');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '26. o projeto é o de antes do passo desfeito');
});

await bloco('27 largura 900 e depois o canto direito', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Largura e direito');
  // Porta a 500 mm do canto esquerdo (a 1085 da planta): 500 + 800 + 2700 pelo direito, como no contrato.
  await salaComAbertura(pagina, 'Porta', 1085);
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await travarLargura(pagina);
  await abrirVistaEm(pagina, -900, -1470);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await campoDoPainel(pagina, 'Do canto direito').click();
  const mostrado = {
    esquerdo: Number(await valorDoCampo(pagina, 'Do canto esquerdo')),
    largura: Number(await valorDoCampo(pagina, 'Largura')),
    direito: Number(await valorDoCampo(pagina, 'Do canto direito')),
  };
  await conferirCampos(pagina, ['Altura']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '27. "Confirmar" fecha o painel');
  const esq = (await cotasDe(pagina, 'trecho'))[0]?.valor ?? NaN;
  const dir = (await cotasDe(pagina, 'trecho')).at(-1)?.valor ?? NaN;
  const larg = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  confere(Math.abs(esq - mostrado.esquerdo) <= 1, `27. a cota do canto esquerdo é a do painel (${esq} de ${mostrado.esquerdo})`);
  confere(Math.abs(larg - mostrado.largura) <= 1, `27. a largura da vista é a do painel (${larg} de ${mostrado.largura})`);
  confere(Math.abs(dir - mostrado.direito) <= 1, `27. a cota do canto direito é a do painel (${dir} de ${mostrado.direito})`);
});

async function corpo28(contexto, erros) {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tremor');
  await salaComAbertura(pagina, 'Porta', -1519);
  const camera = await transformacaoDaCamera(pagina);
  const d = (await cotasDe(pagina, 'trecho'))[0].valor;
  const l = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  const h = (await cotasDe(pagina, 'abertura-altura'))[0].valor;
  const [x, y] = await naVista(pagina, d + l / 2, h / 2);
  // Um dedo que treme 3 px: pointerdown, um pointermove de 3 px e pointerup.
  await enviar(pagina, [
    { t: 'pointerdown', id: 1, tipo: 'touch', x, y },
    { t: 'pointermove', id: 1, tipo: 'touch', x: x + 3, y: y + 3 },
    { t: 'pointerup', id: 1, tipo: 'touch', x: x + 3, y: y + 3 },
  ]);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Porta', `28. o tremor abre o painel da porta (${await tituloDoPainel(pagina)})`);
  confere((await transformacaoDaCamera(pagina)) === camera, '28. o transform da câmera é o mesmo depois do toque com tremor');
}
await bloco('28 toque com tremor não mexe na câmera', corpo28);
await bloco('28 toque com tremor não mexe na câmera (com movimento)', corpo28, { movimento: true });

await bloco('29 caneta com o dedo apoiado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Caneta e dedo');
  await salaComAbertura(pagina, 'Porta', -1519);
  const vazio = await pontoVazioDaVista(pagina);
  if (vazio === null) throw new Error('não há ponto vazio na vista');
  const [vx, vy] = vazio;
  const cameraAntes = await transformacaoDaVista(pagina);
  // 1. um dedo encosta num ponto vazio e arrasta 40 px para a direita, sem soltar.
  await enviar(pagina, arrastePx(5, 'touch', [vx, vy], [vx + 40, vy], 8));
  // 2. o dedo fica apoiado por 400 ms.
  await pagina.waitForTimeout(400);
  // 3. a câmera mudou com o arrasto (em relação à de antes do dedo).
  const cameraComDedo = await transformacaoDaVista(pagina);
  confere(cameraComDedo !== cameraAntes, '29. o dedo apoiado já arrastou a câmera');
  // 4. a caneta toca a cota de largura da porta, na posição depois do arrasto.
  const cota = (await cotasDe(pagina, 'abertura-largura'))[0];
  if (!cota) throw new Error('não há a cota de largura da porta na vista');
  await enviar(pagina, [
    { t: 'pointerdown', id: 6, tipo: 'pen', x: cota.x, y: cota.y },
    { t: 'pointerup', id: 6, tipo: 'pen', x: cota.x, y: cota.y },
  ]);
  await pagina.waitForTimeout(300);
  // 5. o painel da porta abre, e a câmera é a mesma de depois do arrasto (não a de antes do dedo).
  confere((await painelDaVista(pagina).count()) === 1, '29. a caneta abre o painel com o dedo apoiado');
  confere((await tituloDoPainel(pagina)) === 'Porta', `29. o painel aberto é o da porta (${await tituloDoPainel(pagina)})`);
  confere((await transformacaoDaVista(pagina)) === cameraComDedo, '29. a caneta não devolve a câmera de antes do dedo');
  // 6. o dedo solta: a câmera e o painel continuam como estavam.
  await enviar(pagina, [{ t: 'pointerup', id: 5, tipo: 'touch', x: vx + 40, y: vy }]);
  await pagina.waitForTimeout(200);
  confere((await transformacaoDaVista(pagina)) === cameraComDedo, '29. soltar o dedo não mexe na câmera');
  confere((await painelDaVista(pagina).count()) === 1, '29. o painel continua aberto depois de soltar o dedo');
});

await bloco('30 a porta nasce a definir', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'A definir');
  await salaComAbertura(pagina, 'Janela', 0);
  const marcas = ['A DEFINIR: altura', 'A DEFINIR: peitoril'];
  const FRASE = 'Medidas ainda não conferidas. Confira em Detalhar parede.';

  // 1. na vista, as cotas da janela saem estimadas: a largura, a altura e o peitoril vêm do padrão.
  const cotas = await cotasDaVista(pagina);
  const de = (qual) => cotas.find((c) => c.qual === qual);
  confere(
    ['abertura-largura', 'abertura-altura', 'abertura-peitoril'].every((qual) => de(qual)?.estimada === true),
    '30. as cotas da janela saem estimadas',
  );
  // 2. no projeto, a janela leva as duas marcas "A DEFINIR".
  let projeto = await exportarProjeto(pagina);
  confere(
    isDeepStrictEqual(marcasDaAbertura(projeto), marcas),
    `30. a janela nasce com as marcas da altura e do peitoril (${JSON.stringify(marcasDaAbertura(projeto))})`,
  );
  // 3. na planta, tocar na janela mostra a frase; "Aplicar" com a largura 1100 não tira a marca.
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await tocarMm(pagina, 0, -1500);
  await esperarPainel(pagina);
  confere(
    (await pagina.locator('section[aria-label="Janela na parede"]').count()) === 1,
    '30. tocar na janela na planta abre "Janela na parede"',
  );
  confere((await fraseDoPainel(pagina)) === FRASE, `30. o painel da planta mostra a frase (${await fraseDoPainel(pagina)})`);
  await capturar(pagina, 'parede-30-planta.png');
  await digitarNoTeclado(pagina, '1100');
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  confere(await painelSumiu(pagina), '30. "Aplicar" fecha o painel da janela');
  projeto = await exportarProjeto(pagina);
  const janela = Object.values(projeto.aberturas)[0];
  confere(Math.abs(janela.largura - 1100) <= 1, `30. "Aplicar" muda a largura para 1100 (${janela.largura})`);
  confere(isDeepStrictEqual(marcasDaAbertura(projeto), marcas), '30. "Aplicar" com a largura 1100 não tira a marca');
  await tocarMm(pagina, 0, -1500);
  await esperarPainel(pagina);
  confere((await fraseDoPainel(pagina)) === FRASE, '30. reaberta, a janela continua com a frase');
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '30. Esc fecha o painel da janela');

  // 4. na vista, tocar nas quatro medidas e "Confirmar" tira a marca e fecha; as três cotas saem em cor cheia.
  await abrirVistaEm(pagina, -900, -1470);
  await pagina.waitForTimeout(300);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await conferirCampos(pagina, ['Do canto esquerdo', 'Largura', 'Altura', 'Peitoril']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '30. com as medidas tocadas, "Confirmar" fecha o painel');
  const confirmadas = await cotasDaVista(pagina);
  confere(
    ['abertura-largura', 'abertura-altura', 'abertura-peitoril'].every(
      (qual) => confirmadas.find((c) => c.qual === qual)?.estimada === false,
    ),
    '30. as três cotas da janela saem em cor cheia',
  );
  projeto = await exportarProjeto(pagina);
  confere(marcasDaAbertura(projeto).length === 0, '30. a janela não tem mais marca "A DEFINIR"');

  // 5. de volta à planta, tocar na janela não mostra a frase.
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await tocarMm(pagina, 0, -1500);
  await esperarPainel(pagina);
  confere(
    (await pagina.locator('section[aria-label="Janela na parede"]').count()) === 1 &&
      !(await textoDoPainel(pagina)).includes('Medidas ainda não conferidas'),
    '30. sem a marca, a planta não mostra a frase',
  );
  await pagina.keyboard.press('Escape');
  await painelSumiu(pagina);

  // 6. "Desfazer" na planta tira a última mudança, que foi a confirmação da vista: as duas marcas voltam.
  // (A vista não desfaz o que foi feito antes de ela abrir; por isso, a planta.)
  await pagina.getByRole('button', { name: /^Desfazer/ }).first().click();
  await pagina.waitForTimeout(300);
  projeto = await exportarProjeto(pagina);
  confere(isDeepStrictEqual(marcasDaAbertura(projeto), marcas), '30. "Desfazer" traz as duas marcas de volta');
});

// 30b. O painel da porta cabe em tela baixa (1180 x 746, o iPad com a barra; e 820 x 1180): com a frase e o teclado,
// "Abrir para o outro lado" fica inteiro no miolo, sem rolagem, a folha tem 500 px ou mais, e as teclas têm 44 px.
await bloco('30b painel da porta cabe em tela baixa', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tela baixa');
  await salaComAbertura(pagina, 'Porta', -1519);
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  for (const [largura, altura, captura] of [
    [1180, 746, 'parede-30b-porta-baixa.png'],
    [820, 1180, null],
  ]) {
    const rotulo = `30b. ${largura}x${altura}`;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    await tocarMm(pagina, -1519, -1500);
    await esperarPainel(pagina);
    confere(
      (await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1,
      `${rotulo}: tocar na porta na planta abre "Porta na parede"`,
    );
    const miolo = await painelDaVista(pagina)
      .locator('.painel-miolo')
      .evaluate((el) => {
        const q = el.getBoundingClientRect();
        return { sh: el.scrollHeight, ch: el.clientHeight, t: q.top, b: q.bottom };
      });
    const botao = await botaoDoPainel(pagina, 'Abrir para o outro lado').boundingBox();
    const folha = await pagina.locator('.folha-caixa').boundingBox();
    const teclas = await painelDaVista(pagina)
      .locator('.tecla')
      .evaluateAll((els) =>
        els.map((el) => {
          const q = el.getBoundingClientRect();
          return { w: q.width, h: q.height };
        }),
      );
    confere(
      miolo.sh <= miolo.ch + 1,
      `${rotulo}: o miolo do painel não rola (scrollHeight ${miolo.sh}, clientHeight ${miolo.ch})`,
    );
    confere(
      botao !== null && botao.y >= miolo.t - 1 && botao.y + botao.height <= miolo.b + 1 && botao.y + botao.height <= altura + 1,
      `${rotulo}: "Abrir para o outro lado" está inteiro no miolo e na tela (${JSON.stringify(botao)})`,
    );
    confere(folha !== null && folha.height >= 500, `${rotulo}: a folha tem 500 px ou mais (${folha?.height})`);
    confere(
      teclas.length === 13 && teclas.every((t) => t.w >= 44 && t.h >= 44),
      `${rotulo}: as 13 teclas têm 44 px ou mais (${teclas.length} teclas, menor ${JSON.stringify(
        teclas.reduce((m, t) => (t.w * t.h < m.w * m.h ? t : m), teclas[0] ?? { w: 0, h: 0 }),
      )})`,
    );
    if (captura) await capturar(pagina, captura);
    await pagina.keyboard.press('Escape');
    confere(await painelSumiu(pagina), `${rotulo}: Esc fecha o painel`);
  }
});

// ---- Blocos 31 a 39 (P3): marcar, confirmar a distância, corrigir, apagar, o outro lado, o contador, a porta, a
// tela baixa, a medida digitada e o recado dentro do painel. Os ajudantes ficam aqui, antes do primeiro bloco que os
// usa. ----

const MSG_MARCAR = 'Toque na parede, no lugar do ponto.';
const MSG_APAGADO = 'Ponto apagado. Use Desfazer para voltar.';
const CONFIRME_A_DISTANCIA = 'Digite a distância, ou toque nela para confirmar.';
const MSG_CONFIRME_PRIMEIRO = 'Confirme ou cancele a medida primeiro.';
const MSG_SALVAR_ANTES = 'Confirme ou cancele a medida antes de salvar.';

// Um toque na vista no ponto (x, z) em mm: x a partir do canto esquerdo visto de dentro, z do piso. `tipo` é o do dedo
// ('touch') ou o da caneta ('pen').
async function tocarNaVista(pagina, x, z, tipo = 'touch') {
  const [px, py] = await naVista(pagina, x, z);
  await tocarPx(pagina, px, py, tipo);
}

// O botão do tipo armado, pelo texto "{nome} ×" (o nome acessível é o aria-label "Parar de marcar: {nome}").
const botaoArmado = (pagina, nome) =>
  pagina.locator('section.vista-parede button[aria-pressed="true"]').filter({ hasText: `${nome} ×` });

// O recado que a vista põe dentro do painel aberto (o `p.painel-aviso`), ou '' sem painel ou sem recado. Não é a faixa.
async function recadoDoPainel(pagina) {
  const aviso = painelDaVista(pagina).locator('p.painel-aviso');
  return (await aviso.count()) === 0 ? '' : aviso.first().innerText();
}

// O botão "Salvar" ou "Salvar alterações" da barra da vista, pelo nome exato.
const botaoSalvarDaVista = (pagina, nome) =>
  pagina.locator('section.vista-parede, header.barra-celular').getByRole('button', { name: nome, exact: true });

// A distância gravada de um ponto, medida a partir do `inicio` da parede, para a distância `daEsquerda` medida do canto
// esquerdo visto de dentro (a parede `comprimento` mm). A sala de baixo fica ao norte da parede (y maior): visto de
// dentro, o `inicio` é o canto esquerdo quando está a leste (x maior); senão, é o direito.
function posicaoNoInicio(parede, daEsquerda, comprimento) {
  return parede.inicio.x > parede.fim.x ? daEsquerda : comprimento - daEsquerda;
}

// O ponto (x, z) da vista em px da tela, como o `naVista`, mas somando a borda do `svg` (a prévia cai exatamente aqui).
async function naVistaExata(pagina, x, z) {
  return pagina.evaluate(
    ([px, pz]) => {
      const svg = document.querySelector('svg.vista-da-parede');
      const r = svg.getBoundingClientRect();
      const [a, , , , e, f] = svg
        .querySelector('g.camera')
        .getAttribute('transform')
        .replace(/matrix\(|\)/g, '')
        .trim()
        .split(/\s+/)
        .map(Number);
      return [r.left + svg.clientLeft + e + a * px, r.top + svg.clientTop + f - a * pz];
    },
    [x, z],
  );
}

// A largura da parede da vista, como a cota de baixo a mostra.
async function larguraDaVista(pagina) {
  return (await cotasDaVista(pagina)).find((c) => c.qual === 'largura')?.valor ?? NaN;
}

// Arma um tipo pela grade: "Marcar ponto", o tipo (a grade fecha) e confere o botão "{nome} ×".
async function armarTipo(pagina, nome) {
  await botaoDaVista(pagina, 'Marcar ponto').click();
  await pagina.waitForSelector('section.painel-croqui .grade-de-tipos', { timeout: 5_000 });
  await painelDaVista(pagina).getByRole('button', { name: nome, exact: true }).click();
  await painelSumiu(pagina);
  confere(
    (await botaoArmado(pagina, nome).count()) === 1,
    `armar "${nome}": o botão mostra "${nome} ×"`,
  );
}

// Os pontos do projeto exportado (a coleção `pontos`, um por id).
async function pontosDoProjeto(pagina) {
  return Object.values((await exportarProjeto(pagina)).pontos ?? {});
}

// O texto do contador da vista ("Faltam N medidas nesta parede"), ou '' quando ele não está na tela.
async function contadorDaVista(pagina) {
  const contador = pagina.locator('section.vista-parede .contador-medidas');
  return (await contador.count()) === 0 ? '' : contador.innerText();
}

// Sala de 4 x 3 m sem divisória e a vista da parede de baixo aberta por dentro; com `travada`, a largura confirmada.
async function abrirSalaDeBaixo(pagina, { travada = false, tipo = 'pen' } = {}) {
  await salaComDivisoria(pagina, { divisoria: false, tipo });
  if (travada) await travarLargura(pagina);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
}

// O painel da vista cabe na tela: o miolo sem rolagem, nenhum botão com menos de 44 px e o rodapé dentro da folha. No
// celular o painel é preso à janela, e não à folha: o rodapé tem de estar inteiro na janela, sem nada por cima.
async function conferirCabeNaTela(pagina, rotulo) {
  const medidas = await painelDaVista(pagina).evaluate((painel) => {
    const miolo = painel.querySelector('.painel-miolo');
    const rodape = painel.querySelector('.painel-rodape');
    const folha = document.querySelector('.folha-caixa')?.getBoundingClientRect();
    const alturas = [...painel.querySelectorAll('button')].map((b) => b.getBoundingClientRect().height);
    const r = rodape?.getBoundingClientRect();
    const celular = document.body.classList.contains('celular');
    const tocaveis = [...(rodape?.querySelectorAll('button') ?? [])].every((b) => {
      const c = b.getBoundingClientRect();
      const alvo = document.elementFromPoint(c.left + c.width / 2, c.top + c.height / 2);
      return alvo === b || b.contains(alvo);
    });
    return {
      celular,
      rodapeNaJanela: Boolean(r && r.top >= 0 && r.bottom <= window.innerHeight && tocaveis),
      sh: miolo?.scrollHeight ?? -1,
      ch: miolo?.clientHeight ?? -1,
      menorBotao: alturas.length ? Math.min(...alturas) : 0,
      rodapeNaFolha: Boolean(r && folha && r.top >= folha.top - 1 && r.bottom <= folha.bottom + 1),
    };
  });
  confere(medidas.sh <= medidas.ch + 1, `${rotulo}: o miolo não rola (scrollHeight ${medidas.sh}, clientHeight ${medidas.ch})`);
  confere(medidas.menorBotao >= 44, `${rotulo}: nenhum botão com menos de 44 px (menor ${medidas.menorBotao.toFixed(1)} px)`);
  if (medidas.celular) confere(medidas.rodapeNaJanela, `${rotulo}: o rodapé está inteiro na janela e tocável`);
  else confere(medidas.rodapeNaFolha, `${rotulo}: o rodapé está dentro da folha`);
}

await bloco('31 marcar uma tomada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Marcar tomada');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await botaoDaVista(pagina, 'Marcar ponto').click();
  await esperarPainel(pagina);
  const grupos = await painelDaVista(pagina).locator('.painel-rotulo').allInnerTexts();
  const escolhas = await painelDaVista(pagina).locator('.grade-de-tipos .escolha').count();
  confere(
    ['Elétrica', 'Água e gás', 'Outros'].every((g) => grupos.includes(g)) && escolhas === 17,
    `31. "Marcar ponto" abre a grade com 3 grupos e 17 tipos (${JSON.stringify(grupos)}; ${escolhas} tipos)`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Tomada baixa', exact: true }).click();
  confere(await painelSumiu(pagina), '31. escolher o tipo fecha a grade');
  confere(
    (await botaoArmado(pagina, 'Tomada baixa').count()) === 1,
    '31. o botão mostra "Tomada baixa ×"',
  );
  confere((await avisoDaVista(pagina) ?? '').includes(MSG_MARCAR), '31. a faixa pede o toque na parede');

  // Caneta em x = 1230 mm, no pixel inteiro mais perto: o painel abre com a distância arredondada a 10 mm, em cinza, e o
  // canto direito pela largura. O navegador entrega a posição em pixel inteiro; nesta folha 1 px passa de 9 mm, e o
  // pixel mais perto erra menos de 5 mm: a leitura arredonda para 1230.
  const [xToque, zToque] = await naVistaExata(pagina, 1230, 500);
  await tocarPx(pagina, Math.round(xToque), Math.round(zToque), 'pen');
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Tomada baixa', `31. o painel é "Tomada baixa" (${await tituloDoPainel(pagina)})`);
  const cinzaEsquerdo = (await campoDoPainel(pagina, 'Do canto esquerdo').locator('strong').getAttribute('class')) ?? '';
  confere(
    cinzaEsquerdo.includes('painel-cinza') && (await valorDoCampo(pagina, 'Do canto esquerdo')) === '1230',
    `31. o canto esquerdo é 1230 em cinza (${await valorDoCampo(pagina, 'Do canto esquerdo')})`,
  );
  const largura = await larguraDaVista(pagina);
  confere(
    Math.abs(Number(await valorDoCampo(pagina, 'Do canto direito')) - (largura - 1230)) <= 1,
    `31. o canto direito é a largura (${largura}) menos 1230 (${await valorDoCampo(pagina, 'Do canto direito')})`,
  );
  const [xPrevia] = await naVistaExata(pagina, 1230, 500);
  const previa = await pagina.locator('svg.vista-da-parede line.previa-do-ponto').boundingBox();
  confere(
    previa !== null && Math.abs(previa.x + previa.width / 2 - xPrevia) <= 1,
    `31. a prévia está em 1230 mm (${previa ? previa.x + previa.width / 2 : 'sem prévia'} px e ${xPrevia} px)`,
  );
  // "Confirmar" sem tocar na distância: o painel fica, com o aviso, e nada é gravado.
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1, '31. "Confirmar" sem a distância mantém o painel');
  confere((await textoDoPainel(pagina)).includes(CONFIRME_A_DISTANCIA), '31. o painel pede a distância');
  confere((await pagina.locator('svg.vista-da-parede g.ponto-da-parede').count()) === 0, '31. sem a distância, nenhum ponto desenhado na parede');
  // Tocar no campo do canto esquerdo e "Confirmar": grava, sem altura, com "TB altura?", e o tipo continua armado.
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '31. "Confirmar" com a distância tocada fecha o painel');
  confere(
    (await pagina.locator('svg.vista-da-parede text').filter({ hasText: 'TB altura?' }).count()) === 1,
    '31. a vista mostra "TB altura?"',
  );
  confere(
    (await botaoArmado(pagina, 'Tomada baixa').count()) === 1,
    '31. o tipo continua armado',
  );
  // O projeto só depois: a exportação troca de aba e desarma.
  const pontos = await pontosDoProjeto(pagina);
  confere(
    pontos.length === 1 && pontos[0].tipo === 'tomada_baixa' && pontos[0].altura == null,
    `31. um ponto de tomada baixa, sem altura (${JSON.stringify(pontos)})`,
  );
  // "Desfazer" uma vez: o ponto some.
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere((await pontosDoProjeto(pagina)).length === 0, '31. "Desfazer" tira o ponto');
});

await bloco('32 canto direito, altura e correção', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Altura e correção');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto direito').click();
  await digitarNoTeclado(pagina, '700');
  const largura = await larguraDaVista(pagina);
  const [xDireito] = await naVistaExata(pagina, largura - 700, 500);
  const previa = await pagina.locator('svg.vista-da-parede line.previa-do-ponto').boundingBox();
  confere(
    previa !== null && Math.abs(previa.x + previa.width / 2 - xDireito) <= 1,
    `32. a prévia anda com o canto direito antes de confirmar (${largura - 700} mm)`,
  );
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '300');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '32. "Confirmar" fecha o painel');
  confere(
    (await pagina.locator('svg.vista-da-parede text').filter({ hasText: 'TB h=300' }).count()) === 1,
    '32. o rótulo é "TB h=300"',
  );
  // Desarmar pelo botão; tocar no ponto abre a correção, sem campo em edição e com o ponto selecionado.
  await botaoArmado(pagina, 'Tomada baixa').click();
  confere(
    (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
    '32. o botão volta a "Marcar ponto"',
  );
  await tocarNaVista(pagina, 3300, 300);
  await esperarPainel(pagina);
  confere(
    (await textoDoPainel(pagina)).includes('Toque numa medida para corrigir.'),
    '32. o ponto abre com "Toque numa medida para corrigir."',
  );
  confere(
    (await painelDaVista(pagina).locator('button.campo-medida.ativo').count()) === 0,
    '32. nenhum campo em edição',
  );
  confere(
    (await pagina.locator('svg.vista-da-parede circle.item-selecionado').count()) === 1,
    '32. o ponto aparece selecionado',
  );
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '1100');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '32. "Confirmar" com a altura 1100 fecha o painel');
  confere(
    (await pagina.locator('svg.vista-da-parede text').filter({ hasText: 'TB h=1100' }).count()) === 1,
    '32. o rótulo é "TB h=1100"',
  );
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(
    (await pagina.locator('svg.vista-da-parede text').filter({ hasText: 'TB h=300' }).count()) === 1,
    '32. "Desfazer" volta a 300',
  );
  // "Apagar": o ponto some e a faixa diz como desfazer; "Desfazer" o traz.
  await tocarNaVista(pagina, 3300, 300);
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Apagar').click();
  confere(await painelSumiu(pagina), '32. "Apagar" fecha o painel');
  confere((await pontosDoProjeto(pagina)).length === 0, '32. "Apagar" tira o ponto');
  confere((await avisoDaVista(pagina) ?? '').includes(MSG_APAGADO), '32. a faixa diz "Ponto apagado. Use Desfazer para voltar."');
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere((await pontosDoProjeto(pagina)).length === 1, '32. "Desfazer" traz o ponto de volta');
  const projeto = await exportarProjeto(pagina);
  const pontos = Object.values(projeto.pontos ?? {});
  const parede = pontos[0] ? projeto.paredes?.[pontos[0].apoio.parede] : undefined;
  const comprimento = parede ? Math.hypot(parede.fim.x - parede.inicio.x, parede.fim.y - parede.inicio.y) : NaN;
  const posicao = pontos[0]?.apoio.posicao ?? NaN;
  // Canto direito de 700: a 700 do canto direito, ou seja, a `comprimento - 700` do esquerdo (visto de dentro).
  const esperada = posicaoNoInicio(parede, comprimento - 700, comprimento);
  confere(
    pontos.length === 1 && Math.abs(posicao - esperada) <= 1,
    `32. a distância gravada é 700 do canto direito: posicao ${posicao}, esperada ${esperada} (parede de ${comprimento} mm)`,
  );
  confere(pontos[0]?.altura === 300, `32. a altura gravada é 300 (${pontos[0]?.altura})`);
});

await bloco('33 desarmar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desarmar');
  await abrirSalaDeBaixo(pagina);
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1234, 500, 'pen');
  await esperarPainel(pagina);
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '33. Esc com o painel aberto fecha o painel');
  confere(
    (await botaoArmado(pagina, 'Tomada baixa').count()) === 1,
    '33. e o tipo continua armado',
  );
  await pagina.keyboard.press('Escape');
  confere(
    (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
    '33. outro Esc, sem painel, desarma',
  );

  // "Voltar para a planta" desarma; a parede reaberta sai desarmada.
  await armarTipo(pagina, 'Tomada baixa');
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  confere(
    (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
    '33. "Voltar para a planta" e reabrir a parede: desarmado',
  );

  // Trocar de aba e voltar desarma, e a faixa que pedia o toque na parede some.
  await armarTipo(pagina, 'Tomada baixa');
  confere(
    ((await avisoDaVista(pagina)) ?? '').includes(MSG_MARCAR),
    '33. armado, antes de trocar de aba, a faixa pede o toque na parede',
  );
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(300);
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 }).catch(() => {});
  confere(
    (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
    '33. trocar de aba e voltar: desarmado',
  );
  confere(
    !((await avisoDaVista(pagina)) ?? '').includes(MSG_MARCAR),
    '33. trocar de aba e voltar: a faixa não diz mais "Toque na parede, no lugar do ponto."',
  );

  // Armado, uma cota fora do corpo da parede abre a cota, não um ponto (sem abertura, a corrente é só a largura).
  await armarTipo(pagina, 'Tomada baixa');
  await tocarCota(pagina, 'largura', 0);
  await esperarPainel(pagina);
  confere(
    (await pagina.locator('section.painel-croqui[aria-label="Ponto na parede"]').count()) === 0,
    '33. armado, tocar numa cota não abre um ponto',
  );
  confere((await pontosDoProjeto(pagina)).length === 0, '33. a cota não cria ponto');
});

await bloco('34 o outro lado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Outro lado');
  await salaComDivisoria(pagina, { divisoria: true });
  await abrirVistaEm(pagina, -40, -900);
  await pagina.waitForTimeout(300);
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '34. o ponto deste lado fica gravado');
  confere((await pagina.locator('svg.vista-da-parede g.ponto-da-parede').count()) === 1, '34. um ponto desenhado deste lado');

  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(400);
  confere(
    (await pagina.locator('svg.vista-da-parede g.ponto-da-parede').count()) === 0,
    '34. do outro lado, o ponto deste lado não aparece',
  );
  confere(
    (await botaoArmado(pagina, 'Tomada baixa').count()) === 1,
    '34. do outro lado, continua armado',
  );
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '34. o toque do outro lado cria um ponto novo');
  const pontos = await pontosDoProjeto(pagina);
  const lados = pontos.map((p) => p.apoio.lado_referencia);
  confere(pontos.length === 2, `34. o projeto tem 2 pontos (${pontos.length})`);
  confere(
    new Set(lados).size === 2 && lados.every((l) => lados.filter((m) => m === l).length === 1),
    `34. cada lado tem 1 ponto (lado_referencia ${JSON.stringify(lados)})`,
  );
  confere(
    (await pagina.locator('svg.vista-da-parede g.ponto-da-parede').count()) === 1,
    '34. do outro lado, o ponto criado aparece e o primeiro não',
  );
});

await bloco('35 contador', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Contador');
  await salaComAbertura(pagina, 'Janela', 0);
  const textoDe = (n) => (n === 1 ? 'Falta 1 medida nesta parede' : `Faltam ${n} medidas nesta parede`);

  // Um ponto sem altura, do lado esquerdo da parede: o painel dele abre à direita e não cobre o contador (canto
  // esquerdo de baixo). Fora da janela (que começa no canto esquerdo).
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1800, 500, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '35. o ponto sem altura fica gravado');
  // A janela (com as marcas), o ponto sem altura e, se o pé-direito for estimado, ele também.
  const peEstimado = (await cotasDaVista(pagina)).find((c) => c.qual === 'pe-direito')?.estimada === true;
  const total = 2 + (peEstimado ? 1 : 0);
  confere(
    (await contadorDaVista(pagina)) === textoDe(total),
    `35. o contador diz "${textoDe(total)}" (diz "${await contadorDaVista(pagina)}")`,
  );

  // Tocar no contador abre a janela; medida a janela, ele abre o ponto com a altura ativa.
  await pagina.locator('section.vista-parede .contador-medidas').click();
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Janela', `35. o contador abre a janela (${await tituloDoPainel(pagina)})`);
  await conferirCampos(pagina, ['Do canto esquerdo', 'Largura', 'Altura', 'Peitoril']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '35. a janela medida fecha o painel');
  confere(
    (await contadorDaVista(pagina)) === textoDe(total - 1),
    `35. com a janela medida, o contador diz "${textoDe(total - 1)}"`,
  );
  await pagina.locator('section.vista-parede .contador-medidas').click();
  await esperarPainel(pagina);
  confere(
    (await tituloDoPainel(pagina)) === 'Tomada baixa' &&
      (await painelDaVista(pagina).locator('button.campo-medida.ativo').innerText()).includes('Altura do piso'),
    '35. tocar no contador abre o ponto com a altura ativa',
  );

  // Com medida digitada, o contador e "Marcar ponto" não trocam o painel nem apagam o que foi digitado, e o painel diz
  // "Confirme ou cancele a medida primeiro.". O contador é clicado de verdade (sem `evaluate`).
  await digitarNoTeclado(pagina, '500');
  await botaoArmado(pagina, 'Tomada baixa').click();
  await botaoDaVista(pagina, 'Marcar ponto').click();
  await pagina.waitForTimeout(200);
  confere(
    (await tituloDoPainel(pagina)) === 'Tomada baixa' &&
      (await valorDoCampo(pagina, 'Altura do piso')) === '500' &&
      (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    '35. com medida digitada, "Marcar ponto" não troca o painel e o painel diz "Confirme ou cancele a medida primeiro."',
  );
  // Entre "Marcar ponto" e o contador, "Salvar alterações": o recado do painel passa a ser a frase de salvar. Só depois
  // disso, o contador: a frase que aparece então é a dele (prova que o contador recusou de verdade).
  await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
  await pagina.waitForTimeout(200);
  confere(
    (await tituloDoPainel(pagina)) === 'Tomada baixa' &&
      (await valorDoCampo(pagina, 'Altura do piso')) === '500' &&
      (await recadoDoPainel(pagina)).includes(MSG_SALVAR_ANTES),
    '35. "Salvar alterações" com 500 digitado põe no painel "Confirme ou cancele a medida antes de salvar."',
  );
  await pagina.locator('section.vista-parede .contador-medidas').click();
  await pagina.waitForTimeout(200);
  confere(
    (await tituloDoPainel(pagina)) === 'Tomada baixa' &&
      (await valorDoCampo(pagina, 'Altura do piso')) === '500' &&
      (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    '35. com medida digitada, o contador não troca o painel, o digitado continua e o painel diz "Confirme ou cancele a medida primeiro."',
  );

  // Confirmar a altura: o ponto ganha 500; o pé-direito (se estimado) é o que falta; no fim, o contador some.
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '35. "Confirmar" com a altura fecha o painel');
  const pontos = await pontosDoProjeto(pagina);
  confere(pontos.length === 1 && pontos[0].altura === 500, `35. o ponto ganha a altura 500 (${pontos[0]?.altura})`);
  if (peEstimado) {
    confere(
      (await contadorDaVista(pagina)) === textoDe(1),
      `35. depois da altura, falta só o pé-direito ("${await contadorDaVista(pagina)}")`,
    );
    await pagina.locator('section.vista-parede .contador-medidas').click();
    await esperarPainel(pagina);
    confere((await tituloDoPainel(pagina)).includes('Pé-direito'), `35. o contador abre o pé-direito (${await tituloDoPainel(pagina)})`);
    await digitarNoTeclado(pagina, '2600');
    await botaoDoPainel(pagina, 'Confirmar').click();
    confere(await painelSumiu(pagina), '35. "Confirmar" do pé-direito fecha o painel');
  }
  confere((await contadorDaVista(pagina)) === '', `35. no fim, o contador some ("${await contadorDaVista(pagina)}")`);
});

await bloco('36 ponto dentro da porta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dentro da porta');
  await salaComAbertura(pagina, 'Porta', -1519);
  const distancia = (await cotasDe(pagina, 'trecho'))[0].valor;
  const largura = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  await armarTipo(pagina, 'Tomada baixa');

  // Primeiro, sem altura, dentro do vão (a porta vai de `distancia` a `distancia + largura`): grava e não avisa (antes
  // do ponto com altura, para a faixa não guardar o aviso antigo).
  await tocarNaVista(pagina, distancia + 150, 500, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '36. o ponto sem altura fica gravado');
  confere(!((await avisoDaVista(pagina)) ?? '').includes('dentro da porta'), '36. sem altura, a faixa não avisa');

  // Dentro do vão da porta, perto do outro canto, com 300 mm de altura (menor que a porta): grava e avisa.
  await tocarNaVista(pagina, distancia + largura - 150, 500, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '300');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '36. o ponto com altura fica gravado');
  confere(
    ((await avisoDaVista(pagina)) ?? '').includes('Este ponto fica dentro da porta.'),
    '36. com altura 300 dentro da porta, a faixa diz "Este ponto fica dentro da porta."',
  );
  const pontos = await pontosDoProjeto(pagina);
  confere(
    pontos.length === 2 && pontos.some((p) => p.altura === 300),
    `36. os dois pontos estão no projeto (${JSON.stringify(pontos.map((p) => p.altura))})`,
  );
});

await bloco('37 cabe na tela', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Cabe na tela');
  await abrirSalaDeBaixo(pagina);
  for (const [largura, altura] of [
    [1180, 746],
    [820, 1180],
  ]) {
    const rotulo = `37. ${largura}x${altura}`;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    await botaoDaVista(pagina, 'Marcar ponto').click();
    await esperarPainel(pagina);
    await conferirCabeNaTela(pagina, `${rotulo}, grade`);
    await capturar(pagina, `ponto-grade-${largura}x${altura}.png`);
    await painelDaVista(pagina).getByRole('button', { name: 'Tomada baixa', exact: true }).click();
    await painelSumiu(pagina);
    await tocarNaVista(pagina, 1234, 500, 'pen');
    await esperarPainel(pagina);
    await botaoDoPainel(pagina, 'Confirmar').click();
    await pagina.waitForTimeout(300);
    confere(
      (await textoDoPainel(pagina)).includes(CONFIRME_A_DISTANCIA),
      `${rotulo}, ponto novo: aparece o aviso de confirmar a distância`,
    );
    await conferirCabeNaTela(pagina, `${rotulo}, ponto novo`);
    await capturar(pagina, `ponto-novo-${largura}x${altura}.png`);
    await pagina.keyboard.press('Escape'); // fecha o painel; o tipo continua armado
    await pagina.keyboard.press('Escape'); // desarma
    confere(
      (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
      `${rotulo}: o segundo Esc desarma`,
    );
  }
});

// ---- Bloco 38 (P3, decisões 11 a 13): a medida digitada não se perde. ----

await bloco('38a e 38b medida digitada no ponto: o toque e "Salvar" não a perdem', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Medida digitada');
  await abrirSalaDeBaixo(pagina, { travada: true });
  // Ponto sem altura do lado esquerdo da parede: o painel dele abre à direita.
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1234, 500, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '38a. o ponto sem altura fica gravado');
  // Abrir pelo contador (a primeira medida que falta é a altura do ponto) e digitar 1100.
  await pagina.locator('section.vista-parede .contador-medidas').click();
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Tomada baixa', `38a. o contador abre o ponto (${await tituloDoPainel(pagina)})`);
  await digitarNoTeclado(pagina, '1100');
  // Toque na linha tracejada desse ponto (x = 1230 mm, o canto esquerdo gravado).
  await tocarNaVista(pagina, 1230, 500);
  await pagina.waitForTimeout(300);
  const painelAberto = (await painelDaVista(pagina).count()) === 1;
  confere(
    painelAberto && (await valorDoCampo(pagina, 'Altura do piso')) === '1100',
    '38a. o toque na linha do ponto mantém o painel com 1100',
  );
  confere(
    (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    '38a. o painel diz "Confirme ou cancele a medida primeiro."',
  );

  // 38b. Com 1100 ainda digitado, "Salvar alterações" não salva: o painel e o 1100 continuam e o painel diz por quê.
  const salvarPendente = botaoSalvarDaVista(pagina, 'Salvar alterações');
  await salvarPendente.click();
  await pagina.waitForTimeout(300);
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await valorDoCampo(pagina, 'Altura do piso')) === '1100',
    '38b. "Salvar alterações" com 1100 digitado mantém o painel e o 1100',
  );
  confere(
    (await recadoDoPainel(pagina)).includes(MSG_SALVAR_ANTES),
    '38b. o painel diz "Confirme ou cancele a medida antes de salvar."',
  );
  confere((await salvarPendente.count()) === 1, '38b. o botão continua "Salvar alterações"');
  // "Cancelar" e "Salvar": o 1100 não entra no projeto e o botão volta a "Salvar".
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '38b. "Cancelar" fecha o painel');
  await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
  await pagina.waitForTimeout(300);
  confere(
    (await botaoSalvarDaVista(pagina, 'Salvar').count()) === 1 &&
      (await botaoSalvarDaVista(pagina, 'Salvar alterações').count()) === 0,
    '38b. depois de "Cancelar" e "Salvar", o botão diz "Salvar"',
  );
  const pontos = await pontosDoProjeto(pagina);
  confere(
    pontos.length === 1 && pontos[0].altura == null,
    `38b. o 1100 não foi gravado no ponto (${JSON.stringify(pontos.map((p) => p.altura))})`,
  );
});

await bloco('38c medida digitada na porta: "Salvar" não salva e o painel fica', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Porta digitada');
  await salaComAbertura(pagina, 'Porta', -1519);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Porta', `38c. tocar no corpo abre "Porta" (${await tituloDoPainel(pagina)})`);
  await campoDoPainel(pagina, 'Altura').click();
  await digitarNoTeclado(pagina, '1100');
  const salvarPendente = botaoSalvarDaVista(pagina, 'Salvar alterações');
  await salvarPendente.click();
  await pagina.waitForTimeout(300);
  confere(
    (await painelDaVista(pagina).count()) === 1 &&
      (await tituloDoPainel(pagina)) === 'Porta' &&
      (await valorDoCampo(pagina, 'Altura')) === '1100',
    '38c. "Salvar alterações" com a altura da porta digitada mantém o painel e o 1100',
  );
  confere(
    (await recadoDoPainel(pagina)).includes(MSG_SALVAR_ANTES),
    '38c. o painel diz "Confirme ou cancele a medida antes de salvar."',
  );
  confere((await salvarPendente.count()) === 1, '38c. o botão continua "Salvar alterações"');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '38c. "Cancelar" fecha o painel');
  await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
  await pagina.waitForTimeout(300);
  confere((await botaoSalvarDaVista(pagina, 'Salvar').count()) === 1, '38c. depois de "Cancelar" e "Salvar", o botão diz "Salvar"');
  const ab = Object.values((await exportarProjeto(pagina)).aberturas ?? {})[0];
  confere(ab !== undefined && ab.altura !== 1100, `38c. a altura 1100 não foi gravada na porta (${ab?.altura})`);
});

await bloco('38d "Tomada baixa ×" com medida digitada: o painel fica e "Confirmar" cria a tomada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tomada desarmada');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1234, 500, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '700');
  await botaoArmado(pagina, 'Tomada baixa').click();
  await pagina.waitForTimeout(300);
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await valorDoCampo(pagina, 'Do canto esquerdo')) === '700',
    '38d. "Tomada baixa ×" deixa o painel com 700',
  );
  confere(
    (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
    '38d. o botão volta a "Marcar ponto"',
  );
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '38d. "Confirmar" fecha o painel');
  const pontos = await pontosDoProjeto(pagina);
  confere(
    pontos.length === 1 && pontos[0].tipo === 'tomada_baixa',
    `38d. "Confirmar" cria a tomada baixa (${JSON.stringify(pontos.map((p) => p.tipo))})`,
  );
  // Os 700 do canto esquerdo digitados foram gravados: a 700 do canto esquerdo, medida a partir do início da parede.
  const projeto = await exportarProjeto(pagina);
  const parede = projeto.paredes?.[pontos[0]?.apoio.parede];
  const comprimento = parede ? Math.hypot(parede.fim.x - parede.inicio.x, parede.fim.y - parede.inicio.y) : NaN;
  const esperada = parede ? posicaoNoInicio(parede, 700, comprimento) : NaN;
  confere(
    Math.abs((pontos[0]?.apoio.posicao ?? NaN) - esperada) <= 1,
    `38d. os 700 digitados do canto esquerdo foram gravados (posicao ${pontos[0]?.apoio.posicao}, esperada ${esperada})`,
  );
});

await bloco('38e "×" sem painel tira a faixa que pedia o toque', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tira a faixa');
  await abrirSalaDeBaixo(pagina);
  await armarTipo(pagina, 'Tomada baixa');
  confere((await avisoDaVista(pagina) ?? '').includes(MSG_MARCAR), '38e. armado, a faixa pede o toque na parede');
  await botaoArmado(pagina, 'Tomada baixa').click();
  // Sem esperar: a faixa tem de sumir logo depois do toque.
  confere(!((await avisoDaVista(pagina)) ?? '').includes(MSG_MARCAR), '38e. o "×" tira a faixa "Toque na parede, no lugar do ponto." na hora');

  // Armado de novo e "Salvar" sem medida digitada: a faixa some e o botão de volta a "Marcar ponto".
  await armarTipo(pagina, 'Tomada baixa');
  confere((await avisoDaVista(pagina) ?? '').includes(MSG_MARCAR), '38e. armado de novo, a faixa pede o toque na parede');
  const salvar = (await botaoSalvarDaVista(pagina, 'Salvar').count()) === 1 ? 'Salvar' : 'Salvar alterações';
  await botaoSalvarDaVista(pagina, salvar).click();
  await pagina.waitForTimeout(300);
  confere(
    !((await avisoDaVista(pagina)) ?? '').includes(MSG_MARCAR),
    `38e. "${salvar}" sem medida digitada tira a faixa "Toque na parede, no lugar do ponto."`,
  );
  confere(
    (await pagina.getByRole('button', { name: 'Marcar ponto', exact: true }).count()) === 1,
    `38e. depois de "${salvar}", o botão volta a "Marcar ponto"`,
  );
});

// ---- Bloco 39 (P3, decisões 11 a 15): o recado fica dentro do painel, some com a próxima ação e não cobre o ponto. ----

await bloco('39 recado dentro do painel: a frase de salvar, a tecla, o foco por cota e o ponto baixo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recado no painel');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await armarTipo(pagina, 'Tomada baixa');

  // (a) Ponto na metade direita (x 3000 de uma parede de 4000), com altura digitada: "Salvar alterações" põe a frase
  // dentro do painel; a caixa do texto cabe na caixa do painel, o elemento no centro dela é o próprio texto, e o miolo
  // não rola. Nas duas orientações do iPad.
  for (const [largura, altura] of [
    [820, 1180],
    [1180, 746],
  ]) {
    const rotulo = `39a. ${largura}x${altura}`;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    await tocarNaVista(pagina, 3000, 500, 'pen');
    await esperarPainel(pagina);
    await campoDoPainel(pagina, 'Altura do piso').click();
    await digitarNoTeclado(pagina, '1100');
    await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
    await pagina.waitForTimeout(300);
    confere((await recadoDoPainel(pagina)).includes(MSG_SALVAR_ANTES), `${rotulo}: "Salvar alterações" põe a frase no painel`);
    const visivel = await painelDaVista(pagina)
      .locator('p.painel-aviso')
      .first()
      .evaluate((el) => {
        const caixa = el.getBoundingClientRect();
        const painel = el.closest('section.painel-croqui').getBoundingClientRect();
        const meio = document.elementFromPoint(caixa.left + caixa.width / 2, caixa.top + caixa.height / 2);
        return (
          caixa.width > 0 &&
          caixa.height > 0 &&
          caixa.left >= painel.left &&
          caixa.right <= painel.right &&
          caixa.top >= painel.top &&
          caixa.bottom <= painel.bottom &&
          meio === el
        );
      });
    confere(visivel, `${rotulo}: a frase está dentro da caixa do painel e é o elemento no centro dela`);
    await conferirCabeNaTela(pagina, rotulo);
    await capturar(pagina, `ponto-recado-${largura}x${altura}.png`);

    // (b) Uma tecla depois disso tira a frase: o Backspace apaga um dígito do campo ativo (1100 vira 110).
    await pagina.keyboard.press('Backspace');
    await pagina.waitForTimeout(200);
    confere(
      (await recadoDoPainel(pagina)) === '' && (await valorDoCampo(pagina, 'Altura do piso')) === '110',
      `${rotulo}: uma tecla tira a frase (o Backspace deixa 110)`,
    );
    await botaoDoPainel(pagina, 'Cancelar').click();
    confere(await painelSumiu(pagina), `${rotulo}: "Cancelar" fecha o painel`);
  }

  // (c) Duas aberturas na parede: uma janela à esquerda (x 1300 da planta, 700 do canto esquerdo) e a porta à direita
  // (ver o bloco 36). Porta com a largura digitada: tocar na cota da altura dela deixa a largura e leva o foco à
  // altura; tocar na outra abertura ou no pé-direito não troca o painel e a frase diz para confirmar.
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await ferramenta(pagina, 'Janela').click();
  await tocarMm(pagina, 1300, -1500);
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1519, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
  await abrirVistaEm(pagina, -900, -1470);
  await pagina.waitForTimeout(300);
  // As cotas vêm da esquerda para a direita: a janela é a 0 das larguras e a porta, a 1.
  await tocarCota(pagina, 'abertura-largura', 1);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Porta', `39c. tocar na cota da largura da porta abre "Porta" (${await tituloDoPainel(pagina)})`);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await tocarCota(pagina, 'abertura-altura', 1);
  await pagina.waitForTimeout(200);
  confere(
    (await tituloDoPainel(pagina)) === 'Porta' &&
      (await valorDoCampo(pagina, 'Largura')) === '900' &&
      (await campoAtivo(pagina)).includes('Altura'),
    '39c. tocar na cota da altura da porta deixa a largura digitada (900) e o foco na altura',
  );
  await tocarCota(pagina, 'abertura-largura', 0);
  await pagina.waitForTimeout(200);
  confere(
    (await tituloDoPainel(pagina)) === 'Porta' &&
      (await valorDoCampo(pagina, 'Largura')) === '900' &&
      (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    '39c. tocar na outra abertura não troca o painel e o painel diz "Confirme ou cancele a medida primeiro."',
  );
  // A frase da outra abertura ainda está no painel: o pé-direito só passa a ser testado depois que ela some. Tocar de
  // novo na cota da altura da porta tira a frase e deixa a largura digitada.
  await tocarCota(pagina, 'abertura-altura', 1);
  await pagina.waitForTimeout(200);
  confere(
    (await recadoDoPainel(pagina)) === '' && (await valorDoCampo(pagina, 'Largura')) === '900',
    '39c. tocar de novo na cota da altura da porta tira a frase e deixa a largura digitada (900)',
  );
  await tocarCota(pagina, 'pe-direito', 0);
  await pagina.waitForTimeout(200);
  confere(
    (await tituloDoPainel(pagina)) === 'Porta' &&
      (await valorDoCampo(pagina, 'Largura')) === '900' &&
      (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    '39c. tocar no pé-direito não troca o painel e o painel diz "Confirme ou cancele a medida primeiro."',
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '39c. "Cancelar" fecha o painel com a largura digitada');

  // (d) Retrato: um ponto gravado baixo (300 mm) abre o painel sem que ele cubra o círculo do ponto.
  await pagina.setViewportSize({ width: 820, height: 1180 });
  await pagina.waitForTimeout(600);
  // "Voltar para a planta" (em (c)) desarmou a marcação: arma de novo.
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 2600, 300, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '300');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '39d. o ponto baixo fica gravado');
  await botaoArmado(pagina, 'Tomada baixa').click();
  await tocarNaVista(pagina, 2600, 300);
  await esperarPainel(pagina);
  const caixaDoPainel = await painelDaVista(pagina).boundingBox();
  const circulo = await pagina.locator('svg.vista-da-parede circle.item-selecionado').boundingBox();
  const cobre =
    caixaDoPainel !== null &&
    circulo !== null &&
    !(
      caixaDoPainel.x + caixaDoPainel.width <= circulo.x ||
      circulo.x + circulo.width <= caixaDoPainel.x ||
      caixaDoPainel.y + caixaDoPainel.height <= circulo.y ||
      circulo.y + circulo.height <= caixaDoPainel.y
    );
  confere(circulo !== null && !cobre, '39d. em retrato, o painel não cobre o círculo do ponto gravado baixo');
});

// ---- Bloco 40: a passagem da planta para a parede (P3), com relógio controlado. ----
// Os blocos 40 pedem movimento (`reducedMotion: 'no-preference'`). O relógio troca o `requestAnimationFrame` por uma
// fila e o `performance.now` por um número: `quadro(pagina, ms)` anda até `ms` depois do primeiro quadro (o da
// chegada medida) e roda a fila de uma vez. O `desligarRelogio` devolve os originais.

// Instala o relógio na página (o que o `RELOGIO` de `/tmp/passagem-capturas/capturar.mjs` faz), e mede o tempo real de cada quadro.
const INSTALAR_RELOGIO = () => {
  const real = { agora: performance.now, quadro: window.requestAnimationFrame };
  const agoraReal = () => real.agora.call(performance);
  let agora = 1000;
  let inicio = null;
  const fila = [];
  Object.defineProperty(performance, 'now', { value: () => agora, configurable: true, writable: true });
  window.requestAnimationFrame = (f) => {
    fila.push(f);
    return fila.length;
  };
  window.__relogio = {
    // Anda até `ms` depois do primeiro `ir` (ou depois do `recomecar`) e roda a fila; devolve o tempo real gasto.
    ir(ms) {
      if (inicio === null) inicio = agora;
      agora = inicio + ms;
      const t0 = agoraReal();
      for (const f of fila.splice(0)) f(agora);
      return agoraReal() - t0;
    },
    recomecar() {
      inicio = null;
    },
    // Devolve os originais e agenda no tempo real o que ficou na fila.
    desligar() {
      Object.defineProperty(performance, 'now', { value: real.agora, configurable: true, writable: true });
      window.requestAnimationFrame = real.quadro;
      for (const f of fila.splice(0)) real.quadro.call(window, f);
      delete window.__relogio;
    },
  };
};

const ligarRelogio = (pagina) => pagina.evaluate(INSTALAR_RELOGIO);
const recomecarRelogio = (pagina) => pagina.evaluate(() => window.__relogio.recomecar());
const quadro = (pagina, ms) => pagina.evaluate((m) => window.__relogio.ir(m), ms);
const desligarRelogio = (pagina) => pagina.evaluate(() => window.__relogio?.desligar());

// O estado da camada agora: `null` sem camada; senão o `data-u` e a opacidade.
const estadoDaCamada = (pagina) =>
  pagina.evaluate(() => {
    const el = document.querySelector('.camada-da-passagem');
    return el ? { u: Number(el.getAttribute('data-u')), opacidade: Number(getComputedStyle(el).opacity) } : null;
  });

// Conta as aparições da camada no DOM (um MutationObserver), a partir de agora.
async function vigiarCamadas(pagina) {
  await pagina.evaluate(() => {
    window.__vigia?.disconnect();
    window.__aparicoes = 0;
    window.__vigia = new MutationObserver((lista) => {
      for (const m of lista) {
        for (const n of m.addedNodes) {
          if (n.nodeType === 1 && (n.matches('.camada-da-passagem') || n.querySelector('.camada-da-passagem'))) {
            window.__aparicoes += 1;
          }
        }
      }
    });
    window.__vigia.observe(document.body, { childList: true, subtree: true });
  });
}
const aparicoesDaCamada = (pagina) => pagina.evaluate(() => window.__aparicoes ?? -1);

// Os 4 cantos do primeiro quadro de `.passagem-frentes` na tela: piso esquerdo, piso direito, topo direito, topo esquerdo.
const cantosDaFrente = (pagina) =>
  pagina.evaluate(() => {
    const camada = document.querySelector('.camada-da-passagem');
    const d = camada?.querySelector('.passagem-frentes')?.getAttribute('d') ?? '';
    const numeros = (d.split(/(?=M)/)[0] ?? '').match(/-?\d+(?:\.\d+)?/g)?.map(Number) ?? [];
    if (numeros.length < 8) return null;
    const r = camada.getBoundingClientRect();
    return [0, 2, 4, 6].map((i) => ({ x: r.left + numeros[i], y: r.top + numeros[i + 1] }));
  });

// Os mesmos 4 cantos da parede de frente, como a vista a desenha (x de 0 à largura, z de 0 a 2700), na tela (com a
// borda de 1 px do svg, como a prévia cai).
async function cantosDaVista(pagina, largura) {
  const saida = [];
  for (const [x, z] of [[0, 0], [largura, 0], [largura, 2700], [0, 2700]]) {
    const [px, py] = await naVistaExata(pagina, x, z);
    saida.push({ x: px, y: py });
  }
  return saida;
}

// A câmera da planta (a folha que não é a vista), como `camera`, mas com o seletor da passagem: a folha da planta
// fica na página mesmo com a vista aberta, e a primeira `svg.folha` pode ser a vista.
async function cameraDaPlanta(pagina) {
  return pagina.evaluate(() => {
    const svg = document.querySelector('section.croqui-secao svg.folha:not(.vista-da-parede)');
    const r = svg.getBoundingClientRect();
    const [a, , , d, e, f] = svg
      .querySelector('g.camera')
      .getAttribute('transform')
      .replace(/matrix\(|\)/g, '')
      .trim()
      .split(/\s+/)
      .map(Number);
    return { a, d, e, f, esquerda: r.left + svg.clientLeft, topo: r.top + svg.clientTop };
  });
}

// Os 2 cantos do piso da face de baixo da sala, na planta (mm), do contorno do cômodo no projeto exportado: a aresta
// de baixo do cômodo, de dentro. Devolve [esquerdo, direito] de quem olha a parede de dentro (esquerdo a leste).
// Lê o contorno, e não a sala de ajudante: o traço da caneta não sai exato.
function cantosDoPisoDaSala(projeto) {
  const contorno = Object.values(projeto.comodos ?? {})[0]?.contorno ?? [];
  const yMin = Math.min(...contorno.map((p) => p.y));
  const xs = contorno.filter((p) => Math.abs(p.y - yMin) <= 1).map((p) => p.x);
  return [
    { x: Math.max(...xs), y: yMin },
    { x: Math.min(...xs), y: yMin },
  ];
}

// A maior distância (px) entre dois conjuntos de pontos de mesmo tamanho, pareados por ordem.
const maiorDistancia = (dos, aos) => Math.max(...dos.map((p, i) => Math.hypot(p.x - aos[i].x, p.y - aos[i].y)));

// A sala 4 x 3 m com uma porta na parede de baixo (sem painel aberto).
async function salaComPorta(pagina) {
  await salaComDivisoria(pagina, { divisoria: false });
  await ferramenta(pagina, 'Porta').click();
  await tocarMm(pagina, -1519, -1500);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
}

// O painel da parede aberto por dentro. O toque é longe da porta (ela vai de x = -1519 para a direita): à direita.
async function abrirPainelDaParede(pagina) {
  await tocarMm(pagina, 1000, -1470);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 });
  await pagina.waitForTimeout(200);
}

async function plantaComPainelDaParede(pagina) {
  await salaComPorta(pagina);
  await abrirPainelDaParede(pagina);
}

// "Detalhar parede" com o relógio já ligado: a ida começa no primeiro `quadro`.
async function detalharComRelogio(pagina) {
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await recomecarRelogio(pagina);
}

// Toques e cliques no ponto (px) da janela, no elemento que está ali (o que o navegador faria).
async function despachar(pagina, x, y, eventos) {
  await pagina.evaluate(
    ([x, y, lista]) => {
      const alvo = document.elementFromPoint(x, y) ?? document.body;
      for (const e of lista) {
        const base = {
          clientX: x,
          clientY: y,
          bubbles: true,
          cancelable: true,
          composed: true,
          button: 0,
          buttons: e.tipo === 'pointerdown' ? 1 : 0,
        };
        if (e.tipo === 'click') alvo.dispatchEvent(new MouseEvent('click', base));
        else alvo.dispatchEvent(new PointerEvent(e.tipo, { ...base, pointerId: e.id, pointerType: 'touch', isPrimary: e.id === 1 }));
      }
    },
    [x, y, eventos],
  );
}

const TOQUE_COM_CLIQUE = [{ tipo: 'pointerdown', id: 1 }, { tipo: 'pointerup', id: 1 }, { tipo: 'click' }];

async function centroDaVista(pagina) {
  const caixa = await pagina.locator('svg.vista-da-parede').boundingBox();
  return [caixa.x + caixa.width / 2, caixa.y + caixa.height / 2];
}

// O meio do corpo da primeira porta da vista (como o bloco 28).
async function pontoDaPorta(pagina) {
  const d = (await cotasDe(pagina, 'trecho'))[0].valor;
  const l = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  const h = (await cotasDe(pagina, 'abertura-altura'))[0].valor;
  return naVista(pagina, d + l / 2, h / 2);
}

// O estado do "Desfazer" da planta (fora da vista): o nome e se está desabilitado.
const estadoDoDesfazer = (pagina) =>
  pagina.$$eval('button', (els) =>
    els
      .filter((b) => /^Desfazer/.test(b.getAttribute('aria-label') ?? b.textContent.trim()) && !b.closest('section.vista-parede'))
      .map((b) => ({ rotulo: b.getAttribute('aria-label') ?? b.textContent.trim(), desabilitado: b.disabled })),
  );

await bloco('40a ida: a camada começa na hora, chega à parede em 480 ms e some em 600 ms', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem ida');
  await salaComPorta(pagina);
  // Os 2 cantos do piso da face na planta, lidos antes de tocar em "Detalhar parede" (a exportação troca de aba e
  // fecha o painel, por isso ela vem antes de abri-lo).
  const piso = cantosDoPisoDaSala(await exportarProjeto(pagina));
  const camPlanta = await cameraDaPlanta(pagina);
  const pisoNaTela = piso.map((p) => {
    const [x, y] = naTela(camPlanta, p.x, p.y);
    return { x, y };
  });
  await abrirPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  const naHora = await estadoDaCamada(pagina);
  confere(naHora !== null && naHora.u === 0, `40a. a camada existe na hora, com data-u 0 (${JSON.stringify(naHora)})`);
  await quadro(pagina, 0);
  const emZero = await cantosDaFrente(pagina);
  const difZero = emZero ? maiorDistancia(emZero.slice(0, 2), pisoNaTela) : NaN;
  confere(difZero <= 0.5, `40a. em 0 ms, os 2 cantos do piso da frente coincidem com os da face na planta (maior diferença ${difZero.toFixed(2)} px)`);
  await quadro(pagina, 240);
  const meio = await estadoDaCamada(pagina);
  confere(meio !== null && Math.abs(meio.u - 0.5) <= 0.02, `40a. em 240 ms, data-u é 0,5 (${meio?.u})`);
  const d = await pagina.evaluate(() => document.querySelector('.camada-da-passagem .passagem-frentes')?.getAttribute('d') ?? '');
  confere(d.length > 0, '40a. em 240 ms, o `d` dos frentes não é vazio');
  await quadro(pagina, 480);
  const largura = (await cotasDaVista(pagina)).find((c) => c.qual === 'largura')?.valor ?? NaN;
  const frente = await cantosDaFrente(pagina);
  const parede = await cantosDaVista(pagina, largura);
  const diferenca = frente ? Math.max(...frente.map((p, i) => Math.hypot(p.x - parede[i].x, p.y - parede[i].y))) : NaN;
  confere(diferenca <= 0.5, `40a. em 480 ms, os 4 cantos da frente coincidem com os da parede da vista (maior diferença ${diferenca.toFixed(2)} px)`);
  await quadro(pagina, 540);
  const apagando = await estadoDaCamada(pagina);
  confere(apagando !== null && Math.abs(apagando.opacidade - 0.5) <= 0.05, `40a. em 540 ms, a opacidade é 0,5 (${apagando?.opacidade})`);
  await quadro(pagina, 600);
  confere((await estadoDaCamada(pagina)) === null, '40a. em 600 ms a camada não existe');
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40b sentido: o canto esquerdo da parede gira no sentido anti-horário', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem sentido');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  const quadros = {};
  for (let ms = 0; ms <= 480; ms += 60) {
    await quadro(pagina, ms);
    quadros[ms] = await cantosDaFrente(pagina);
  }
  const [c0, c120, c480] = [quadros[0], quadros[120], quadros[480]];
  confere(c0 !== null && c0[0].x > c0[1].x, `40b. em 0 ms, o canto esquerdo começa à direita do outro (${JSON.stringify(c0)})`);
  confere(c120 !== null && c120[0].y < c120[1].y, '40b. em 120 ms, o canto esquerdo está acima do outro (Y menor)');
  confere(c480 !== null && c480[0].x < c480[1].x, `40b. em 480 ms, o canto esquerdo termina à esquerda do outro (${JSON.stringify(c480)})`);
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40c volta: a camada volta à planta em 450 ms; o projeto e o "Desfazer" ficam como antes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem volta');
  await salaComPorta(pagina);
  const plantaAntes = await transformacaoDaCamera(pagina);
  // (a exportação troca de aba e fecha o painel: o painel abre depois dela)
  const projetoAntes = await exportarProjeto(pagina);
  const desfazerAntes = await estadoDoDesfazer(pagina);
  await abrirPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 600);
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  // Os 4 cantos da vista, guardados antes de voltar: a volta começa neles.
  const cantosDaParede = await cantosDaVista(pagina, await larguraDaVista(pagina));
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await recomecarRelogio(pagina);
  const naHora = await estadoDaCamada(pagina);
  confere(naHora !== null && naHora.u === 1, `40c. a volta: a camada existe na hora, com data-u 1 (${JSON.stringify(naHora)})`);
  await quadro(pagina, 0);
  const emZero = await cantosDaFrente(pagina);
  const difZero = emZero ? maiorDistancia(emZero, cantosDaParede) : NaN;
  confere(difZero <= 0.5, `40c. em 0 ms da volta, os 4 cantos coincidem com os da vista guardada (maior diferença ${difZero.toFixed(2)} px)`);
  await quadro(pagina, 175);
  const meio = await estadoDaCamada(pagina);
  confere(meio !== null && Math.abs(meio.u - 0.5) <= 0.02, `40c. em 175 ms, data-u é 0,5 (${meio?.u})`);
  await quadro(pagina, 350);
  // Em 350 ms o piso da frente já está na planta: os 2 cantos de baixo coincidem com os da face na planta.
  const camPlanta = await cameraDaPlanta(pagina);
  const pisoNaTela = cantosDoPisoDaSala(projetoAntes).map((p) => {
    const [x, y] = naTela(camPlanta, p.x, p.y);
    return { x, y };
  });
  const emFim = await cantosDaFrente(pagina);
  const difFim = emFim ? maiorDistancia(emFim.slice(0, 2), pisoNaTela) : NaN;
  confere(difFim <= 0.5, `40c. em 350 ms, os 2 cantos do piso coincidem com os da planta (maior diferença ${difFim.toFixed(2)} px)`);
  await quadro(pagina, 450);
  confere((await estadoDaCamada(pagina)) === null, '40c. em 450 ms a camada some');
  await desligarRelogio(pagina);
  confere((await transformacaoDaCamera(pagina)) === plantaAntes, '40c. o transform da planta é o de antes de abrir');
  confere(isDeepStrictEqual(await exportarProjeto(pagina), projetoAntes), '40c. o projeto exportado é o de antes de abrir');
  confere(isDeepStrictEqual(await estadoDoDesfazer(pagina), desfazerAntes), '40c. o "Desfazer" continua como antes');
}, { movimento: true });

await bloco('40d toque no meio da passagem, sobre a porta: ela some e nenhum painel abre; o mesmo toque depois do fim abre a porta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem toque');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 200);
  // Sobre a porta, onde ela está na vista final (a camada não recebe toque: é `pointer-events: none`). Conta-se o
  // `pointerdown` que chega à vista: o toque engolido não pode chegar a ela.
  await pagina.evaluate(() => {
    window.__toquesNaVista = 0;
    document.querySelector('section.vista-parede').addEventListener('pointerdown', () => (window.__toquesNaVista += 1));
  });
  const [px, py] = await pontoDaPorta(pagina);
  await despachar(pagina, px, py, TOQUE_COM_CLIQUE);
  confere((await estadoDaCamada(pagina)) === null, '40d. o toque no meio tira a camada');
  const toquesNaVista = await pagina.evaluate(() => window.__toquesNaVista);
  confere(toquesNaVista === 0, `40d. o toque no meio não chegou à vista (${toquesNaVista} pointerdown)`);
  confere(
    (await pagina.locator('section[aria-label="Parede"], section.painel-croqui').count()) === 0,
    '40d. nenhum painel abre com o toque no meio',
  );
  await desligarRelogio(pagina);
  await despachar(pagina, px, py, TOQUE_COM_CLIQUE);
  const abriu = await esperarPainel(pagina).then(() => true, () => false);
  const titulo = abriu ? await tituloDoPainel(pagina) : '';
  confere(titulo === 'Porta', `40d. o mesmo toque, depois do fim, abre o painel da porta (${abriu ? titulo : 'nenhum painel'})`);
}, { movimento: true });

await bloco('40d2 toque no "Voltar para a planta" no meio da ida: a camada some e a vista continua aberta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem toque voltar');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 200);
  // Conta-se o `pointerdown` que chega à vista (o botão está dentro dela): o toque engolido não pode chegar ao botão.
  await pagina.evaluate(() => {
    window.__toquesNaVista = 0;
    document.querySelector('section.vista-parede').addEventListener('pointerdown', () => (window.__toquesNaVista += 1));
  });
  const caixa = await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).boundingBox();
  await despachar(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2, TOQUE_COM_CLIQUE);
  confere((await estadoDaCamada(pagina)) === null, '40d2. o toque no botão tira a camada');
  const toquesNaVista = await pagina.evaluate(() => window.__toquesNaVista);
  confere(toquesNaVista === 0, `40d2. o toque no botão não chegou à vista (${toquesNaVista} pointerdown)`);
  confere((await pagina.locator('section.vista-parede').count()) === 1, '40d2. a vista continua aberta');
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40e tecla no meio da passagem: Escape tira a camada e a vista continua aberta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem tecla');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 200);
  // Um ouvinte de `keydown` em bolha na janela: conta as teclas que chegam até ele (o engolido não chega).
  await pagina.evaluate(() => {
    window.__teclas = [];
    window.addEventListener('keydown', (e) => window.__teclas.push(e.key));
  });
  await pagina.keyboard.press('Escape');
  confere((await estadoDaCamada(pagina)) === null, '40e. Escape em 200 ms tira a camada');
  confere((await pagina.locator('section.vista-parede').count()) === 1, '40e. a vista continua aberta');
  const escapeEngolido = await pagina.evaluate(() => window.__teclas.filter((k) => k === 'Escape').length);
  confere(escapeEngolido === 0, `40e. o Escape engolido não chegou à janela (${escapeEngolido})`);
  await desligarRelogio(pagina);
  await pagina.keyboard.press('Escape');
  const depois = await pagina.evaluate(() => window.__teclas.filter((k) => k === 'Escape').length);
  confere(depois === 1, `40e. a tecla depois do fim chega à janela (${depois})`);
}, { movimento: true });

await bloco('40f palma apoiada: um pointerup que não desceu na passagem não a termina', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem palma');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 200);
  const [cx, cy] = await centroDaVista(pagina);
  await despachar(pagina, cx, cy, [{ tipo: 'pointerup', id: 7 }]);
  await quadro(pagina, 240);
  confere((await estadoDaCamada(pagina)) !== null, '40f. o pointerup de um ponteiro que não desceu não tira a camada');
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40g aba no meio da passagem: trocar de aba leva a vista de volta sem camada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem aba');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 200);
  await clicarAba(pagina, 'Planta');
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  confere(
    (await pagina.locator('section.vista-parede').count()) === 1 && (await estadoDaCamada(pagina)) === null,
    '40g. de volta em "Croqui", a vista está aberta e sem camada',
  );
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40h "Salvar" não anima: com a ida terminada, a camada nunca aparece depois', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem salvar');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 600);
  await vigiarCamadas(pagina);
  await botaoDaVista(pagina, /^Salvar/).click();
  const depois = [];
  for (const ms of [616, 632, 648, 664, 680]) {
    await quadro(pagina, ms);
    depois.push(await estadoDaCamada(pagina));
  }
  const aparicoes = await aparicoesDaCamada(pagina);
  confere(
    depois.every((e) => e === null) && aparicoes === 0,
    `40h. "Salvar" não anima: nos 5 quadros depois, a camada não existiu (${aparicoes} aparições)`,
  );
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40i faixa visível: a faixa da largura estimada fica acima da camada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Passagem faixa');
  await plantaComPainelDaParede(pagina);
  await ligarRelogio(pagina);
  await detalharComRelogio(pagina);
  await quadro(pagina, 0);
  await quadro(pagina, 200);
  const medido = await pagina.evaluate(() => {
    const faixa = document.querySelector('.faixas-folha');
    const camada = document.querySelector('.camada-da-passagem');
    return {
      temCamada: camada !== null,
      texto: faixa?.textContent ?? '',
      zFaixa: faixa ? Number(getComputedStyle(faixa).zIndex) : NaN,
      zCamada: camada ? Number(getComputedStyle(camada).zIndex) : NaN,
    };
  });
  confere(medido.temCamada && medido.texto.includes('ainda é estimada'), `40i. em 200 ms, a faixa da largura estimada está na tela (${medido.texto})`);
  confere(medido.zFaixa > medido.zCamada, `40i. o z-index da faixa é maior que o da camada (${medido.zFaixa} e ${medido.zCamada})`);
  await capturar(pagina, 'passagem-meio.png');
  await desligarRelogio(pagina);
}, { movimento: true });

await bloco('40j "Ver do outro lado" não cria camada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Outro lado');
  await salaComDivisoria(pagina, { divisoria: true });
  await abrirVistaEm(pagina, -40, -900);
  await vigiarCamadas(pagina);
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(400);
  const aparicoes = await aparicoesDaCamada(pagina);
  confere(aparicoes === 0 && (await estadoDaCamada(pagina)) === null, `40j. "Ver do outro lado" não cria camada (${aparicoes} aparições)`);
}, { movimento: true });

await bloco('40j sem movimento: "Detalhar parede" e "Voltar para a planta" não criam camada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Sem movimento');
  await plantaComPainelDaParede(pagina);
  await vigiarCamadas(pagina);
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  const aparicoes = await aparicoesDaCamada(pagina);
  confere(aparicoes === 0 && (await estadoDaCamada(pagina)) === null, `40j. sem movimento, nenhuma camada aparece (${aparicoes} aparições)`);
});

await bloco('40k obra grande: 200 paredes, até 61 blocos na camada e o tempo real dos quadros numa ida', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Obra grande');
  // A sala de 4 x 3 m e, dentro dela, 200 paredes soltas e separadas (cada traço de 100 mm faz uma parede): 20 colunas por 10 linhas.
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO);
  await ajustar(pagina);
  await pagina.waitForTimeout(200);
  const inicioObra = Date.now();
  for (let linha = 0; linha < 10; linha++) {
    for (let coluna = 0; coluna < 20; coluna++) {
      const x = -1800 + 180 * coluna;
      const y = -1000 + 200 * linha;
      await tracar(pagina, [[x, y], [x + 100, y]]);
    }
  }
  console.log(`40k. montar as 200 paredes levou ${((Date.now() - inicioObra) / 1000).toFixed(1)} s`);
  await pagina.waitForTimeout(300);
  const paredes = await contarParedes(pagina);
  confere(paredes >= 190, `40k. o projeto tem perto de 200 paredes (${paredes})`);
  // Das 200 medidas só cabem umas 40 na folha, e quais ficam depende do id sorteado de cada parede. Um toque num ponto
  // fixo caía às vezes numa medida. Escolhe a parede mais longe das caixas de texto das medidas.
  const camObra = await camera(pagina);
  const caixas = await pagina.$$eval('g.cotas g.cota', (els) => els.map((e) => e.getBoundingClientRect()).map((r) => [r.left, r.top, r.right, r.bottom]));
  const folga = (p) => {
    const [px, py] = naTela(camObra, ...p);
    return Math.min(...caixas.map(([x0, y0, x1, y1]) => Math.max(x0 - px, px - x1, y0 - py, py - y1)));
  };
  const livre = Array.from({ length: 200 }, (_, i) => [-1750 + 180 * (i % 20), -1000 + 200 * Math.floor(i / 20)]).reduce((a, b) => (folga(b) > folga(a) ? b : a));
  confere(folga(livre) >= 22, `40k. há uma parede longe das medidas (${livre}: ${folga(livre).toFixed(0)} px)`);
  await tocarMm(pagina, ...livre);
  await pagina.waitForSelector('section[aria-label="Parede"]', { timeout: 5_000 });
  await pagina.waitForTimeout(200);
  // Sem relógio: a ida corre no tempo real. Um `requestAnimationFrame` seguido anota o intervalo entre quadros e, em
  // cada um, quantos blocos a camada tem.
  await pagina.evaluate(() => {
    const amostras = { intervalos: [], blocos: 0, visto: false, parar: false };
    window.__amostras = amostras;
    let anterior = null;
    const passo = (t) => {
      if (anterior !== null) amostras.intervalos.push(t - anterior);
      anterior = t;
      const camada = document.querySelector('.camada-da-passagem');
      if (camada) {
        amostras.visto = true;
        const d = camada.querySelector('.passagem-outras')?.getAttribute('d') ?? '';
        amostras.blocos = Math.max(amostras.blocos, (d.match(/M /g) ?? []).length / 6);
      }
      if (!amostras.parar) requestAnimationFrame(passo);
    };
    requestAnimationFrame(passo);
  });
  await pagina.getByRole('button', { name: 'Detalhar parede', exact: true }).click();
  await pagina.waitForFunction(
    () => window.__amostras.visto && document.querySelector('.camada-da-passagem') === null,
    undefined,
    { timeout: 10_000 },
  );
  const { intervalos, blocos } = await pagina.evaluate(() => {
    window.__amostras.parar = true;
    return window.__amostras;
  });
  const media = intervalos.reduce((soma, t) => soma + t, 0) / intervalos.length;
  console.log(
    `40k. intervalo real entre requestAnimationFrame numa ida (${intervalos.length} intervalos, relógio desligado): média ${media.toFixed(2)} ms, pior ${Math.max(...intervalos).toFixed(2)} ms; neste Chromium por software; não prova o iPad`,
  );
  confere(blocos >= 1 && blocos <= 61, `40k. a camada tem no máximo 61 blocos em .passagem-outras (maior: ${blocos})`);
}, { movimento: true });

// ---- Blocos 41 a 41i (M3a-1): "Desenhar móvel" na vista da parede. Os ajudantes ficam aqui, antes do primeiro bloco
// que os usa. Contornos em mm da vista: x a partir do canto esquerdo visto de dentro, z do piso. ----

const CONTORNE = 'Contorne o lugar do móvel num traço só.';
const DESENHAR_MOVEL = 'Desenhar móvel';
const CONTORNO_BALCAO = [[500, 40], [1300, 40], [1300, 870], [500, 870], [500, 40]];
const CONTORNO_TORRE = [[3200, 2100], [3200, 20], [2600, 20], [2600, 2100], [3200, 2100]];
const CONTORNO_AEREO = [[1500, 2150], [2300, 2150], [2300, 1450], [1500, 1450], [1500, 2150]];
const CONTORNO_DIREITA = [[2500, 40], [3300, 40], [3300, 870], [2500, 870], [2500, 40]];
const CONTORNO_ESTREITO = [[2500, 40], [2530, 40], [2530, 870], [2500, 870], [2500, 40]];
const RETA = [[500, 40], [1300, 40]];

// Os eventos de um traço pelos pontos `[x, z]` em mm da vista: a caneta (ou o dedo, com `tipo: 'touch'`) desce no
// primeiro ponto, anda seis passos por lado e sobe no último. Com `tremor` (o padrão), cada ponto leva o tremor de até
// 1,5 px do `tracar`; sem ele, os pontos são exatos. A conta é a do `naVistaExata` (a borda do svg e o `e`/`f` da câmera),
// feita uma vez por traço. Devolve a lista de eventos, para mandar inteira ou em pedaços (com um botão clicado no meio).
async function eventosDoRisco(pagina, pontosMm, { tremor = true, tipo = 'pen', id = 1, noPixel = false } = {}) {
  const { esquerda, topo, a } = await pagina.evaluate(() => {
    const svg = document.querySelector('svg.vista-da-parede');
    const r = svg.getBoundingClientRect();
    const [escala, , , , e, f] = svg
      .querySelector('g.camera')
      .getAttribute('transform')
      .replace(/matrix\(|\)/g, '')
      .trim()
      .split(/\s+/)
      .map(Number);
    return { esquerda: r.left + svg.clientLeft + e, topo: r.top + svg.clientTop + f, a: escala };
  });
  let semente = tipo === 'touch' ? 9 : 7;
  const sortear = () => {
    semente = (semente * 1103515245 + 12345) % 2147483648;
    return (semente / 2147483648) * 3 - 1.5;
  };
  // `noPixel`: cada ponto vai ao pixel inteiro mais perto (o navegador corta a fração do ponteiro, e numa escala pequena o
  // corte passa dos 5 mm do arredondamento a 10 mm).
  const arredondar = noPixel ? Math.round : (v) => v;
  const naTelaDaVista = ([x, z]) => [arredondar(esquerda + a * x), arredondar(topo - a * z)];
  const pontos = [];
  for (let i = 0; i < pontosMm.length - 1; i++) {
    const [x0, z0] = pontosMm[i];
    const [x1, z1] = pontosMm[i + 1];
    for (let k = 0; k < 6; k++) {
      const t = k / 6;
      const [px, py] = naTelaDaVista([x0 + (x1 - x0) * t, z0 + (z1 - z0) * t]);
      pontos.push(tremor ? [px + sortear(), py + sortear()] : [px, py]);
    }
  }
  pontos.push(naTelaDaVista(pontosMm.at(-1)));
  return [
    { t: 'pointerdown', id, tipo, x: pontos[0][0], y: pontos[0][1] },
    ...pontos.slice(1).map(([x, y]) => ({ t: 'pointermove', id, tipo, x, y })),
    { t: 'pointerup', id, tipo, x: pontos.at(-1)[0], y: pontos.at(-1)[1] },
  ];
}

// Risca na vista um traço (`eventosDoRisco` mandado de uma vez). Com `tremor: false`, o traço é o exato dos pontos.
async function riscarNaVista(pagina, pontosMm, opcoes = {}) {
  await enviar(pagina, await eventosDoRisco(pagina, pontosMm, opcoes));
}

const botaoDesenhar = (pagina) =>
  pagina.locator('section.vista-parede button[aria-pressed]').filter({ hasText: /^Móvel( ×)?$/ });
const desenhoLigado = async (pagina) => (await botaoDesenhar(pagina).getAttribute('aria-pressed')) === 'true';

async function ligarDesenho(pagina) {
  await botaoDesenhar(pagina).click();
  await pagina.waitForSelector('section.vista-parede button[aria-label="Parar de desenhar móvel"]', { timeout: 5_000 });
}

async function esperarDesenhoDesligado(pagina) {
  await pagina
    .waitForFunction(
      () =>
        [...document.querySelectorAll('section.vista-parede button[aria-pressed="false"]')].some((b) =>
          b.textContent.trim() === 'Móvel',
        ),
      undefined,
      { timeout: 5_000 },
    )
    .catch(() => {});
}

async function desligarDesenho(pagina) {
  await pagina.locator('section.vista-parede button[aria-label="Parar de desenhar móvel"]').click();
  await esperarDesenhoDesligado(pagina);
}

// A sala de baixo e a vista aberta por dentro; "Desenhar móvel" ligado, se `ligado`; a largura travada, se `travada`.
async function vistaComDesenho(pagina, { travada = false, ligado = true } = {}) {
  await abrirSalaDeBaixo(pagina, { travada });
  if (ligado) await ligarDesenho(pagina);
}

const escolhaMarcada = async (pagina, nome) =>
  (await painelDaVista(pagina).getByRole('button', { name: nome, exact: true }).getAttribute('aria-pressed')) === 'true';

async function esperarEscolha(pagina, nome) {
  await pagina
    .waitForFunction(
      (n) =>
        [...document.querySelectorAll('section.painel-croqui button.escolha[aria-pressed="true"]')].some(
          (b) => b.textContent.trim() === n,
        ),
      nome,
      { timeout: 5_000 },
    )
    .catch(() => {});
}

// As medidas que o painel "Móvel novo" mostra ("Largura 800 mm, altura 870 mm"), em mm.
function medidasDoMovelNovo(texto) {
  const m = /Largura ([\d.,]+) mm, altura ([\d.,]+) mm/.exec(texto ?? '');
  return m ? { largura: Number(m[1].replace(',', '.')), altura: Number(m[2].replace(',', '.')) } : null;
}

// A prévia (`rect.previa-do-movel`) na tela, em px, e o tamanho dela em mm, pela escala da vista. `null` sem prévia.
async function previaDoMovel(pagina) {
  const rect = pagina.locator('svg.vista-da-parede rect.previa-do-movel');
  if ((await rect.count()) === 0) return null;
  const caixa = await rect.boundingBox();
  const a = escalaDe(await transformacaoDaVista(pagina));
  const recusada = ((await rect.getAttribute('class')) ?? '').includes('recusada');
  return { caixa, recusada, largura: caixa.width / a, altura: caixa.height / a };
}

// A prévia saiu de lugar, de tamanho ou de recusa (mais de 1 px). Sem uma das duas, não saiu.
const previaMudou = (antes, depois) =>
  Boolean(antes && depois) &&
  (antes.recusada !== depois.recusada ||
    ['x', 'y', 'width', 'height'].some((k) => Math.abs(antes.caixa[k] - depois.caixa[k]) > 1));

// O "Desfazer" da parede de frente (no cabeçalho): se está desligado e o aria-label (o nome do passo que ele desfaz).
const estadoDoDesfazerDaVista = (pagina) =>
  pagina.$$eval('section.vista-parede button, header.barra-celular button:not(.nome-do-projeto)', (els) =>
    els
      .filter((b) => /^Desfazer/.test(b.getAttribute('aria-label') ?? ''))
      .map((b) => ({ texto: b.textContent.trim(), desabilitado: b.disabled, rotulo: b.getAttribute('aria-label') })),
  );

// As formas da imagem da parede na vista (`data-formas`), ou 0 se a parede não tem imagem.
async function formasDaVista(pagina) {
  const imagem = pagina.locator('section.vista-parede image.desenho-da-parede');
  if ((await imagem.count()) === 0) return 0;
  return Number(await imagem.getAttribute('data-formas'));
}

// O id da parede de baixo da sala (y -1500 nos dois cantos) no projeto exportado.
const idDaParedeDeBaixo = (projeto) =>
  Object.entries(projeto.paredes ?? {}).find(([, p]) => p.inicio.y === -1500 && p.fim.y === -1500)?.[0];

const moveisDoProjeto = (projeto) => Object.values(projeto.moveis ?? {});

// Quantos traços de tinta têm pontos: a `polyline.tinta` existe sempre; só o traço em curso tem pontos.
const tintasComPontos = (pagina) =>
  pagina.$$eval('svg.vista-da-parede polyline.tinta', (els) => els.filter((e) => (e.getAttribute('points') ?? '').trim() !== '').length);

// O risco reto fora de móvel: a frase do motor (a mesma do pedido do desenho dentro de móvel).
const RISCO_FORA = 'Contorne o lugar do móvel num traço só. Um risco reto põe divisória ou prateleira dentro de um móvel.';
// O pedido do desenho depois que a caneta tocou a tela (contrato J2): sem móvel, e com móvel (com o risco reto). Antes
// da caneta, valem CONTORNE e RISCO_FORA, como antes.
const CONTORNE_CANETA = 'Contorne com a caneta o lugar do móvel, num traço só.';
const CONTORNE_CANETA_COM_MOVEL = `${CONTORNE_CANETA} Um risco reto põe divisória ou prateleira dentro de um móvel.`;
// Verdadeiro se o texto traz uma das quatro frases do pedido do desenho. As negativas ("a faixa não traz o pedido") usam esta.
const temPedido = (texto) =>
  [CONTORNE, RISCO_FORA, CONTORNE_CANETA, CONTORNE_CANETA_COM_MOVEL].some((frase) => (texto ?? '').includes(frase));
// O contorno do balcão sem tremor: a prévia tem de sair exata (800 x 870 mm, do piso a 870 mm de altura).
// Conta: o navegador entrega a posição do ponteiro em pixel inteiro, cortando a fração (`client_x` é inteiro),
// e neste zoom 1 px são 6,9 mm. A leitura fica de 0 a 6,9 mm à esquerda do riscado e de 0 a 6,9 mm acima. Por
// isso o riscado tem meio pixel de folga: a esquerda, 503,4 mm, lê entre 496,5 e 503,4 (500); a direita, 1303,4 mm,
// lê entre 1296,5 e 1303,4 (1300); o topo, 866,6 mm, lê entre 866,6 e 873,5 (870), qualquer que seja o corte.
const CONTORNO_BALCAO_EXATO = [[503.4, 42], [1303.4, 42], [1303.4, 866.6], [503.4, 866.6], [503.4, 42]];
// Um contorno de 2 mm de largura e 400 mm de altura no meio do que a vista mostra: a prévia sai "recusada", com 2 px (o
// mínimo do desenho).
async function contornoFinoNoMeio(pagina) {
  const [x, z] = await pagina.evaluate(() => {
    const svg = document.querySelector('svg.vista-da-parede');
    const r = svg.getBoundingClientRect();
    const [a, , , , e, f] = svg.querySelector('g.camera').getAttribute('transform').replace(/matrix\(|\)/g, '').trim().split(/\s+/).map(Number);
    return [(r.width / 2 - e) / a, (f - r.height / 2) / a];
  });
  return [[x, z - 200], [x + 2, z - 200], [x + 2, z + 200], [x, z + 200], [x, z - 200]];
}

await bloco('41 contornar com a caneta cria o balcão', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel balcao');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  confere(
    (await botaoDesenhar(pagina).innerText()).includes('Móvel ×') && (await desenhoLigado(pagina)),
    '41. "Desenhar móvel" ligado mostra "Móvel ×" e aria-pressed true',
  );
  confere(
    (await pagina.locator('section.vista-parede button[aria-label="Parar de desenhar móvel"]').count()) === 1,
    '41. o botão ligado tem o aria-label "Parar de desenhar móvel"',
  );
  // A sala é desenhada com a caneta (o dedo está desligado): a frase é a com caneta.
  confere((await textoDaFaixa(pagina)).includes(CONTORNE_CANETA), '41. ligar avisa o contorno na faixa (com caneta)');

  const desfazerAntes = await estadoDoDesfazerDaVista(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '41. o contorno abre o painel "Móvel novo"');
  confere(await escolhaMarcada(pagina, 'Balcão'), '41. o painel põe "Balcão" marcado');
  confere(!temPedido(await textoDaFaixa(pagina)), '41. abrir o painel tira da faixa o pedido do contorno');

  const frase = (await fraseDoPainel(pagina)).trim();
  confere(frase === 'Largura 800 mm, altura 870 mm', `41. o painel diz exatamente "Largura 800 mm, altura 870 mm" (${frase})`);
  const previa = await previaDoMovel(pagina);
  const [x0, y0] = await naVistaExata(pagina, 500, 870);
  const [x1, y1] = await naVistaExata(pagina, 1300, 0);
  const c = previa?.caixa;
  // A caixa do svg inclui a borda de 2 px da prévia: tira 1 px de cada lado, e a conta é a 1 px.
  confere(
    Boolean(c) &&
      !previa.recusada &&
      Math.abs(c.x + 1 - x0) <= 1 &&
      Math.abs(c.y + 1 - y0) <= 1 &&
      Math.abs(c.x + c.width - 1 - x1) <= 1 &&
      Math.abs(c.y + c.height - 1 - y1) <= 1,
    `41. a prévia é o retângulo (500, 0) a (1300, 870), a 1 px, sem a borda (${JSON.stringify(c)}; esperado ${[x0, y0, x1, y1].map((v) => v.toFixed(1)).join(', ')})`,
  );
  // Com o "Móvel novo" aberto, o "Desfazer" é o da prévia: diz "Desfazer móvel novo" e está habilitado.
  const desfazerNaPrevia = await estadoDoDesfazerDaVista(pagina);
  confere(
    desfazerNaPrevia.length === 1 && desfazerNaPrevia[0].rotulo === 'Desfazer móvel novo' && !desfazerNaPrevia[0].desabilitado,
    `41. com o "Móvel novo" aberto, o "Desfazer" diz "Desfazer móvel novo" e está habilitado (${JSON.stringify(desfazerNaPrevia)})`,
  );
  // "Cancelar" tira a prévia, e o "Desfazer" volta ao estado de antes: nada gravado. Depois, o contorno de novo.
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(
    JSON.stringify(await estadoDoDesfazerDaVista(pagina)) === JSON.stringify(desfazerAntes),
    '41. depois de "Cancelar", o "Desfazer" da vista tem o estado de antes (nada gravado)',
  );
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);

  const formasAntes = await formasDaVista(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '41. "Criar" fecha o painel');
  await esperarTexto(pagina, 'Balcão criado.', 10_000).catch(() => {});
  confere((await textoDaFaixa(pagina)).includes('Balcão criado.'), '41. a faixa diz "Balcão criado."');
  confere(await desenhoLigado(pagina), '41. o desenho continua ligado depois de "Criar"');
  confere((await tintasComPontos(pagina)) === 0, '41. a tinta sai quando o traço acaba');
  await pagina
    .waitForFunction(
      (antes) => {
        const imagem = document.querySelector('section.vista-parede image.desenho-da-parede');
        return imagem !== null && Number(imagem.getAttribute('data-formas')) > antes;
      },
      formasAntes,
      { timeout: 10_000 },
    )
    .catch(() => {});
  const formasDepois = await formasDaVista(pagina);
  confere(formasDepois > formasAntes, `41. a imagem da parede muda: data-formas de ${formasAntes} para ${formasDepois}`);

  // "Exportar" troca de aba e desliga o desenho: fica por último.
  const projeto = await exportarProjeto(pagina);
  const moveis = moveisDoProjeto(projeto);
  confere(moveis.length === 1, `41. o projeto exportado tem 1 móvel (${moveis.length})`);
  // A parede de baixo é a reta mais baixa do projeto; o móvel tem de estar encostado nela.
  const paredeDoMovel = projeto.paredes?.[moveis[0]?.encostado_em];
  const alturas = Object.values(projeto.paredes ?? {})
    .filter((p) => p.inicio.y === p.fim.y)
    .map((p) => p.inicio.y);
  confere(
    Boolean(paredeDoMovel) &&
      paredeDoMovel.inicio.y === paredeDoMovel.fim.y &&
      paredeDoMovel.inicio.y === Math.min(...alturas),
    `41. o móvel está encostado na parede de baixo (parede do encostado_em ${JSON.stringify(paredeDoMovel)}; menor y entre as paredes retas ${Math.min(...alturas)})`,
  );
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  const depois = await exportarProjeto(pagina);
  confere(moveisDoProjeto(depois).length === 0, '41. "Desfazer" uma vez tira o móvel');
});

await bloco('41b tipos e cancelar', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel tipos');
  await vistaComDesenho(pagina, { travada: true });
  const desfazerAntes = await estadoDoDesfazerDaVista(pagina);
  // Os traços com tremor têm folga de 20 mm: o tremor de 1,5 px e o arredondamento do desenho, neste zoom.
  const folga = 20 * escalaDe(await transformacaoDaVista(pagina));
  // A base da prévia, em px, sem a borda de 1 px que o svg põe em volta (o piso é o y de z = 0).
  const baseDe = (previaDoCaso) => (previaDoCaso ? previaDoCaso.caixa.y + previaDoCaso.caixa.height - 1 : NaN);

  // Torre: contorno alto, do lado direito, começando pelo alto à direita.
  await riscarNaVista(pagina, CONTORNO_TORRE);
  await esperarPainel(pagina);
  confere(await escolhaMarcada(pagina, 'Torre'), '41b. o contorno alto abre o painel com "Torre" marcado');

  // Com a prévia aberta, um contorno novo (Aéreo, no alto da parede) troca a prévia: a base fica a 1450 mm.
  await riscarNaVista(pagina, CONTORNO_AEREO);
  await esperarEscolha(pagina, 'Aéreo');
  confere(await escolhaMarcada(pagina, 'Aéreo'), '41b. um contorno novo com a prévia aberta troca a prévia: "Aéreo" marcado');
  const [, baseAereo] = await naVistaExata(pagina, 1500, 1450);
  const [, piso] = await naVistaExata(pagina, 1500, 0);
  const aereo = await previaDoMovel(pagina);
  confere(
    Math.abs(baseDe(aereo) - baseAereo) <= folga,
    `41b. a base do Aéreo fica a 1450 mm do piso (${baseDe(aereo).toFixed(1)} px; esperado ${baseAereo.toFixed(1)}; folga ${folga.toFixed(1)} px)`,
  );
  const medidasAereo = medidasDoMovelNovo(await fraseDoPainel(pagina));
  confere(
    medidasAereo !== null && Math.abs(medidasAereo.largura - 800) <= 20,
    `41b. o Aéreo tem 800 mm de largura, com 20 mm de folga (${JSON.stringify(medidasAereo)})`,
  );

  // Balcão: a prévia desce ao piso. De volta ao Aéreo: a base volta a 1450 mm.
  await painelDaVista(pagina).getByRole('button', { name: 'Balcão', exact: true }).click();
  await esperarEscolha(pagina, 'Balcão');
  const balcao = await previaDoMovel(pagina);
  confere(
    previaMudou(aereo, balcao) && Math.abs(baseDe(balcao) - piso) <= folga,
    `41b. o Balcão desce ao piso: a prévia muda e a base fica no piso (${baseDe(balcao).toFixed(1)} px; piso ${piso.toFixed(1)})`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Aéreo', exact: true }).click();
  await esperarEscolha(pagina, 'Aéreo');
  const voltou = await previaDoMovel(pagina);
  confere(
    Math.abs(baseDe(voltou) - baseAereo) <= folga,
    `41b. Balcão e de volta ao Aéreo: a base volta a 1450 mm (${baseDe(voltou).toFixed(1)} px; esperado ${baseAereo.toFixed(1)})`,
  );

  // Nicho tem a mesma geometria que o Aéreo: trocar não muda a prévia. "Criar" põe o Nicho e a faixa diz "Nicho criado.".
  await painelDaVista(pagina).getByRole('button', { name: 'Nicho', exact: true }).click();
  await esperarEscolha(pagina, 'Nicho');
  const nicho = await previaDoMovel(pagina);
  confere(
    (await escolhaMarcada(pagina, 'Nicho')) && Boolean(nicho) && !previaMudou(voltou, nicho),
    `41b. trocar o Aéreo por Nicho não muda a prévia (antes ${JSON.stringify(voltou)}; depois ${JSON.stringify(nicho)})`,
  );
  const podeCriarNicho = (await botaoDoPainel(pagina, 'Criar').count()) === 1;
  confere(podeCriarNicho, '41b. com o Nicho, "Criar" aparece');
  if (podeCriarNicho) {
    await botaoDoPainel(pagina, 'Criar').click();
    confere(await painelSumiu(pagina), '41b. "Criar" do Nicho fecha o painel');
    await esperarTexto(pagina, 'Nicho criado.', 10_000).catch(() => {});
    confere((await textoDaFaixa(pagina)).includes('Nicho criado.'), '41b. a faixa diz "Nicho criado."');
    await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
    await botaoDaVista(pagina, 'Desfazer').click();
    await pagina.waitForTimeout(300);
  }

  // "Cancelar" fecha e não grava: um contorno novo, cancelado, deixa o "Desfazer" como estava.
  const desfazerAntesDoCancelar = await estadoDoDesfazerDaVista(pagina);
  await riscarNaVista(pagina, CONTORNO_TORRE);
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '41b. "Cancelar" fecha o painel');
  confere(
    JSON.stringify(await estadoDoDesfazerDaVista(pagina)) === JSON.stringify(desfazerAntesDoCancelar),
    '41b. "Cancelar" não grava: o "Desfazer" da vista fica como estava',
  );
  const projeto = await exportarProjeto(pagina);
  confere(moveisDoProjeto(projeto).length === 0, `41b. nenhum móvel no projeto depois de Nicho desfeito e "Cancelar" (${moveisDoProjeto(projeto).length})`);
});

await bloco('41c dedo, dois dedos e desligado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel dedos');
  // A sala é desenhada com o mouse: nenhuma caneta tocou a página até o dedo riscar.
  await aproximarSePreciso(pagina);
  await tracar(pagina, RETANGULO, { tipo: 'mouse' });
  await ajustar(pagina);
  await pagina.waitForSelector('g.cotas g.cota', { timeout: 10_000 });
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  await ligarDesenho(pagina);

  // Sem caneta na página, o dedo risca: abre o painel, e a câmera não anda.
  const cameraAntes = await transformacaoDaVista(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO, { tipo: 'touch' });
  await esperarPainel(pagina);
  confere((await transformacaoDaVista(pagina)) === cameraAntes, '41c. um dedo risca e a câmera não anda');
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '41c. o dedo abre o "Móvel novo"');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // Antes do primeiro toque de caneta, uma pinça com o desenho ligado: a câmera anda, e nenhum painel nem tinta.
  const cameraAntesDaPinca = await transformacaoDaVista(pagina);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(300);
  confere((await transformacaoDaVista(pagina)) !== cameraAntesDaPinca, '41c. antes da caneta, a pinça com o dedo muda a câmera');
  confere((await painelDaVista(pagina).count()) === 0, '41c. antes da caneta, a pinça não abre painel');
  confere((await tintasComPontos(pagina)) === 0, '41c. antes da caneta, a pinça não deixa tinta');

  // Depois que uma caneta toca (um toque no vazio, que não risca nada), o dedo arrasta a câmera com o desenho ligado.
  await tocarNaVista(pagina, 3000, 300, 'pen');
  await pagina.waitForTimeout(200);
  const [cx, cy] = await centroDaVista(pagina);
  const antesDoDedo = await transformacaoDaVista(pagina);
  await enviar(pagina, arrastePx(1, 'touch', [cx, cy], [cx - 120, cy]));
  await pagina.waitForTimeout(300);
  confere((await transformacaoDaVista(pagina)) !== antesDoDedo, '41c. com caneta já usada, o dedo arrasta a câmera com o desenho ligado');
  confere((await painelDaVista(pagina).count()) === 0, '41c. o arrasto do dedo não abre painel');

  // Dois dedos: a câmera anda, e nenhum painel abre.
  const antesDaPinca = await transformacaoDaVista(pagina);
  await pincaNaVista(pagina);
  await pagina.waitForTimeout(300);
  confere((await transformacaoDaVista(pagina)) !== antesDaPinca, '41c. dois dedos mudam a câmera');
  confere((await painelDaVista(pagina).count()) === 0, '41c. dois dedos não abrem painel');

  // Desligado: a caneta arrasta e não risca; o dedo arrasta a câmera.
  await desligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO, { tipo: 'pen' });
  await pagina.waitForTimeout(300);
  confere((await tintasComPontos(pagina)) === 0, '41c. desligado, a caneta não deixa tinta');
  confere((await painelDaVista(pagina).count()) === 0, '41c. desligado, a caneta não abre painel');
  confere(!temPedido(await textoDaFaixa(pagina)), '41c. desligado, a caneta não põe o pedido na faixa');
  const [dx, dy] = await centroDaVista(pagina);
  const cameraAntesDoDedo = await transformacaoDaVista(pagina);
  await enviar(pagina, arrastePx(1, 'touch', [dx, dy], [dx + 120, dy]));
  await pagina.waitForTimeout(300);
  confere((await transformacaoDaVista(pagina)) !== cameraAntesDoDedo, '41c. desligado, o dedo arrasta a câmera');

  const projeto = await exportarProjeto(pagina);
  confere(moveisDoProjeto(projeto).length === 0, `41c. nenhum móvel criado nesta sequência (${moveisDoProjeto(projeto).length})`);
});

await bloco('41d recusas: risco reto, contorno de 30 mm e de 2 mm, medida digitada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel recusas');
  // A porta em x = 0 (vista: 2000 a 2900 mm): o toque de abrir a vista, em x = -900, cai fora dela.
  await salaComAbertura(pagina, 'Porta', 0);
  await ligarDesenho(pagina);

  // Um contorno cancelado tira a faixa do pedido; depois, o risco reto fora de móvel põe a faixa dele (RISCO_FORA).
  await riscarNaVista(pagina, CONTORNO_DIREITA);
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(!temPedido(await textoDaFaixa(pagina)), '41d. sem a faixa do pedido, antes do risco reto');
  await riscarNaVista(pagina, RETA);
  await pagina.waitForTimeout(300);
  confere((await textoDaFaixa(pagina)).includes(RISCO_FORA), `41d. risco reto dá a faixa "${RISCO_FORA}"`);
  confere((await painelDaVista(pagina).count()) === 0, '41d. risco reto não abre painel');

  // Contorno de 30 mm: a vista amplia até 30 mm terem 12 px ou mais; o painel mostra a frase do limite, a prévia sai
  // "recusada" e não há "Criar".
  for (let i = 0; i < 6 && 30 * escalaDe(await transformacaoDaVista(pagina)) < 12; i++) {
    await pincaNaVista(pagina);
    await pagina.waitForTimeout(200);
  }
  await riscarNaVista(pagina, CONTORNO_ESTREITO);
  await esperarPainel(pagina);
  const erro = await erroDoPainel(pagina);
  confere(erro.trim() !== '', `41d. contorno de 30 mm: o painel mostra a frase do limite (${erro.trim() || 'sem frase'})`);
  confere(
    (await pagina.locator('svg.vista-da-parede rect.previa-do-movel.recusada').count()) === 1,
    '41d. a prévia do contorno de 30 mm sai "recusada"',
  );
  confere((await botaoDoPainel(pagina, 'Criar').count()) === 0, '41d. com recusa, não há "Criar"');
  // Com o "Móvel novo" aberto e recusado, um risco reto não some calado: a recusa dele ("Crie ou cancele o móvel novo
  // primeiro.", `PRIMEIRO_O_NOVO` no código) entra no painel, junto da frase do limite, e o painel segue aberto.
  await riscarNaVista(pagina, RETA);
  await pagina.waitForTimeout(300);
  const textoRecusado = await textoDoPainel(pagina);
  const frasePrimeiro = 'Crie ou cancele o móvel novo primeiro.';
  confere(
    textoRecusado.includes(erro.trim()) && textoRecusado.includes(frasePrimeiro),
    `41d. "Móvel novo" recusado, com risco reto: o painel tem a frase do limite e "${frasePrimeiro}" (${textoRecusado.replace(/\s+/g, ' ').trim().slice(0, 240)})`,
  );
  confere((await painelDaVista(pagina).count()) === 1, '41d. "Móvel novo" recusado, com risco reto: o painel segue aberto');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // Contorno de 2 mm de largura e 400 mm de altura, no meio da vista ampliada: a prévia sai recusada, com a caixa dentro da vista
  // e a frase do limite. A caixa (com o traço de 2 px) tem de ter 1,9 px ou mais de lado, sem o traço.
  await riscarNaVista(pagina, await contornoFinoNoMeio(pagina), { tremor: false });
  await esperarPainel(pagina);
  const erroFino = await erroDoPainel(pagina);
  const finoRecusada = await previaDoMovel(pagina);
  const telaDaVista = await pagina.locator('svg.vista-da-parede').boundingBox();
  const caixa = finoRecusada?.caixa;
  const dentroDaTela =
    Boolean(caixa) &&
    caixa.x >= telaDaVista.x &&
    caixa.y >= telaDaVista.y &&
    caixa.x + caixa.width <= telaDaVista.x + telaDaVista.width &&
    caixa.y + caixa.height <= telaDaVista.y + telaDaVista.height;
  confere(
    erroFino.trim() !== '' && Boolean(finoRecusada?.recusada) && dentroDaTela && caixa.width - 2 >= 1.9,
    `41d. contorno de 2 mm: a frase do limite, a prévia recusada, dentro da vista e com 1,9 px ou mais sem o traço (${erroFino.trim() || 'sem frase'}; ${JSON.stringify(caixa)}; vista ${JSON.stringify(telaDaVista)})`,
  );
  confere((await botaoDoPainel(pagina, 'Criar').count()) === 0, '41d. contorno de 2 mm: não há "Criar"');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // Medida digitada na porta: o contorno não abre o "Móvel novo"; o painel da porta diz para confirmar primeiro.
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '900');
  await riscarNaVista(pagina, CONTORNO_DIREITA);
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    `41d. com medida digitada na porta, o painel diz "${MSG_CONFIRME_PRIMEIRO}"`,
  );
  confere(
    (await pagina.locator('section[aria-label="Porta na parede"]').count()) === 1 &&
      !(await tituloDoPainel(pagina)).includes('Móvel novo'),
    '41d. com medida digitada, o contorno não abre o "Móvel novo"',
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
});

await bloco('41e ligar e desligar: Marcar ponto, Esc e Voltar para a planta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel ligar');
  await vistaComDesenho(pagina);

  // "Marcar ponto" com o desenho ligado e um "Móvel novo" aberto: desliga o desenho, fecha a prévia e abre a grade.
  await riscarNaVista(pagina, CONTORNO_BALCAO);
  await esperarPainel(pagina);
  await botaoDaVista(pagina, 'Marcar ponto').click();
  await pagina.waitForSelector('section.painel-croqui .grade-de-tipos', { timeout: 5_000 });
  confere(!(await desenhoLigado(pagina)), '41e. "Marcar ponto" desliga o "Desenhar móvel"');
  confere((await tituloDoPainel(pagina)).includes('Marcar ponto'), '41e. "Marcar ponto" troca o "Móvel novo" pela grade');
  confere((await pagina.locator('svg.vista-da-parede rect.previa-do-movel').count()) === 0, '41e. "Marcar ponto" fecha a prévia');
  await painelDaVista(pagina).getByRole('button', { name: 'Fechar', exact: true }).click();
  await painelSumiu(pagina);

  // "Desenhar móvel" com um ponto armado: desarma o ponto e liga o desenho.
  await armarTipo(pagina, 'Tomada baixa');
  await ligarDesenho(pagina);
  confere((await botaoArmado(pagina, 'Tomada baixa').count()) === 0, '41e. "Desenhar móvel" desarma o ponto armado');

  // Esc com o "Móvel novo" aberto só fecha o painel; sem painel, Esc desliga o desenho.
  await riscarNaVista(pagina, CONTORNO_BALCAO);
  await esperarPainel(pagina);
  await pagina.keyboard.press('Escape');
  confere(await painelSumiu(pagina), '41e. Esc com o "Móvel novo" aberto fecha o painel');
  confere(await desenhoLigado(pagina), '41e. Esc com painel aberto deixa o desenho ligado');
  await pagina.keyboard.press('Escape');
  await esperarDesenhoDesligado(pagina);
  confere(!(await desenhoLigado(pagina)), '41e. Esc sem painel desliga o desenho');

  // "Voltar para a planta" e entrar de novo: o desenho volta desligado, sem faixa sobrando.
  await ligarDesenho(pagina);
  confere((await textoDaFaixa(pagina)).includes(CONTORNE_CANETA), '41e. ligar de novo, com a caneta já usada, põe o pedido na faixa');
  await botaoDaVista(pagina, 'Voltar para a planta').click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  confere(!(await desenhoLigado(pagina)), '41e. ao entrar de novo na vista, o desenho está desligado');
  confere(!temPedido(await textoDaFaixa(pagina)), '41e. ao entrar de novo, a faixa não traz o pedido do contorno');
});

await bloco('41f layout: o "Móvel novo" cabe nas três telas, e o botão Desenhar não sai da tela', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel layout');
  await vistaComDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO);
  await esperarPainel(pagina);
  for (const [largura, altura, captura] of [
    [1180, 820, 'parede-41-previa.png'],
    [820, 1180, null],
    [1180, 746, null],
  ]) {
    const rotulo = `41f. ${largura}x${altura}`;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    await conferirCabeNaTela(pagina, rotulo);
    const barra = await botaoDesenhar(pagina).boundingBox();
    confere(
      barra !== null && barra.x >= 0 && barra.y >= 0 && barra.x + barra.width <= largura + 1 && barra.y + barra.height <= altura + 1,
      `${rotulo}: o botão "Desenhar móvel" inteiro na tela (${JSON.stringify(barra)})`,
    );
    if (captura) await capturar(pagina, captura);
  }
  await pagina.setViewportSize({ width: 1180, height: 820 });
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Criar').click();
  await esperarTexto(pagina, 'Balcão criado.', 10_000).catch(() => {});
  confere((await textoDaFaixa(pagina)).includes('Balcão criado.'), '41f. "Criar" põe a faixa "Balcão criado."');
  await capturar(pagina, 'parede-41-criado.png');
});

// Espera dois quadros de pintura: o que um clique ou um Esc mudou já está na tela.
const doisQuadros = (pagina) =>
  pagina.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));

await bloco('41g traço interrompido: botão, Ajustar, Esc, pointercancel e "Ver do outro lado" no meio do contorno não deixam nada', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel interrompido');
  await vistaComDesenho(pagina, { travada: true, ligado: false });
  const meio = Math.floor((await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false })).length / 2);

  // (a) Desligado: a caneta começa, o botão liga no meio, e o contorno termina: nada abre.
  const evA = await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await enviar(pagina, evA.slice(0, meio));
  await ligarDesenho(pagina);
  await enviar(pagina, evA.slice(meio));
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '41g. (a) desligado, o traço que começou antes de ligar não abre painel');
  confere((await tintasComPontos(pagina)) === 0, '41g. (a) desligado, o traço que começou antes de ligar não deixa tinta');

  // (b) Ligado: no meio do contorno, desliga (sem tinta logo depois do clique) e liga; ao terminar, nada abre e não sobra tinta.
  const evB = await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await enviar(pagina, evB.slice(0, meio));
  await desligarDesenho(pagina);
  await doisQuadros(pagina);
  confere((await tintasComPontos(pagina)) === 0, '41g. (b) desligar no meio: sem tinta logo depois do clique');
  await ligarDesenho(pagina);
  await enviar(pagina, evB.slice(meio));
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '41g. (b) desligar e ligar no meio: ao terminar, nada abre');
  confere((await tintasComPontos(pagina)) === 0, '41g. (b) desligar e ligar no meio: não sobra tinta');

  // (c) Ligado, no meio, "Ajustar": sem tinta logo depois do clique, o desenho segue ligado, e ao terminar nada abre.
  const evC = await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await enviar(pagina, evC.slice(0, meio));
  await pagina.locator('section.vista-parede').getByRole('button', { name: 'Ajustar', exact: true }).click();
  await doisQuadros(pagina);
  confere(await desenhoLigado(pagina), '41g. (c) "Ajustar" no meio deixa o desenho ligado');
  confere((await tintasComPontos(pagina)) === 0, '41g. (c) "Ajustar" no meio: sem tinta logo depois do clique');
  await enviar(pagina, evC.slice(meio));
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '41g. (c) "Ajustar" no meio: ao terminar o contorno, nada abre');
  confere((await tintasComPontos(pagina)) === 0, '41g. (c) "Ajustar" no meio: não sobra tinta');

  // (c2) Ligado, no meio, "Aproximar" (só na barra do tablet): a escala muda, e o contorno riscado metade em cada escala
  // não vira móvel: sem tinta logo depois do clique, e ao terminar nada abre. "Ajustar" volta a câmera.
  const evC2 = await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await enviar(pagina, evC2.slice(0, meio));
  confere((await tintasComPontos(pagina)) > 0, '41g. (c2) antes do "Aproximar", há tinta do traço em curso');
  await botaoDaVista(pagina, 'Aproximar').click();
  await doisQuadros(pagina);
  confere((await tintasComPontos(pagina)) === 0, '41g. (c2) "Aproximar" no meio: sem tinta logo depois do clique');
  await enviar(pagina, evC2.slice(meio));
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '41g. (c2) "Aproximar" no meio: ao terminar o contorno, nada abre');
  await pagina.locator('section.vista-parede').getByRole('button', { name: 'Ajustar', exact: true }).click();
  await doisQuadros(pagina);

  // (d) Ligado, no meio, pointercancel: sem tinta e sem painel. Parte do (c): o desenho segue ligado.
  const evD = await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await enviar(pagina, evD.slice(0, meio));
  await enviar(pagina, [{ t: 'pointercancel', id: 1, tipo: 'pen', x: evD[meio].x, y: evD[meio].y }]);
  await pagina.waitForTimeout(300);
  confere((await tintasComPontos(pagina)) === 0, '41g. (d) pointercancel no meio: sem tinta');
  confere((await painelDaVista(pagina).count()) === 0, '41g. (d) pointercancel no meio: sem painel');

  // (e) Esc no meio do traço: sem tinta logo depois, nenhum painel ao terminar o contorno, e o desenho fica desligado.
  const evE = await eventosDoRisco(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await enviar(pagina, evE.slice(0, meio));
  await pagina.keyboard.press('Escape');
  await doisQuadros(pagina);
  confere((await tintasComPontos(pagina)) === 0, '41g. (e) Esc no meio do traço: sem tinta logo depois');
  await enviar(pagina, evE.slice(meio));
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '41g. (e) Esc no meio: ao terminar o contorno, nenhum painel');
  confere(!(await desenhoLigado(pagina)), '41g. (e) Esc no meio: o desenho fica desligado');
  await pagina.close();

  // (f) Numa divisória, "Ver do outro lado" no meio do traço: sem painel ao terminar o contorno.
  const outra = await paginaNova(contexto, erros);
  await novoProjeto(outra, 'Desenhar movel interrompido divisoria');
  await salaComDivisoria(outra, { divisoria: true });
  await abrirVistaEm(outra, -40, -900);
  await ligarDesenho(outra);
  const evF = await eventosDoRisco(outra, CONTORNO_BALCAO_EXATO, { tremor: false });
  const meioF = Math.floor(evF.length / 2);
  await enviar(outra, evF.slice(0, meioF));
  await outra.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await doisQuadros(outra);
  await enviar(outra, evF.slice(meioF));
  await outra.waitForTimeout(300);
  confere((await painelDaVista(outra).count()) === 0, '41g. (f) "Ver do outro lado" no meio do traço: nenhum painel ao terminar');
  await outra.close();
});

await bloco('41h mão apoiada e prévia aberta', async (contexto, erros) => {
  let pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel mao');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);

  // (a) Dedo apoiado e parado; a caneta contorna: o painel é o do contorno.
  const [dx, dy] = await naVistaExata(pagina, 3000, 1500);
  await enviar(pagina, [{ t: 'pointerdown', id: 2, tipo: 'touch', x: dx, y: dy }]);
  // Com o dedo apoiado, a folha ganha 40 px de margem no topo e não se mede de novo durante o gesto, para o desenho não pular no meio dele. A medida nova entra quando a caneta encosta, e aí o desenho anda 20 px (metade dos 40 px que a folha perdeu de altura): por isso os pontos são calculados depois desse passo, como a pessoa vê o desenho.
  await pagina.evaluate(() => {
    document.querySelector('.folha-caixa').style.marginTop = '40px';
  });
  await doisQuadros(pagina);
  const [cx, cy] = await naVistaExata(pagina, 503.4, 400);
  await enviar(pagina, [{ t: 'pointerdown', id: 1, tipo: 'pen', x: cx, y: cy }]);
  await doisQuadros(pagina);
  // Os pontos seguintes saem da mesma conta do `naVistaExata`; o primeiro é a caneta já encostada, então não se repete.
  const resto = (
    await eventosDoRisco(
      pagina,
      [
        [503.4, 400],
        [503.4, 866.6],
        [1303.4, 866.6],
        [1303.4, 42],
        [503.4, 42],
        [503.4, 400],
      ],
      { tremor: false },
    )
  ).slice(1);
  await enviar(pagina, resto);
  await esperarPainel(pagina);
  await enviar(pagina, [{ t: 'pointerup', id: 2, tipo: 'touch', x: dx, y: dy }]);
  confere(
    (await tituloDoPainel(pagina)).includes('Móvel novo') && (await escolhaMarcada(pagina, 'Balcão')),
    '41h. dedo apoiado e a caneta contornam: o "Móvel novo" com "Balcão" marcado',
  );
  confere(
    (await fraseDoPainel(pagina)).trim() === 'Largura 800 mm, altura 870 mm',
    `41h. dedo apoiado: a frase do painel é a do contorno (800 x 870 mm; deu "${await fraseDoPainel(pagina)}")`,
  );
  await pagina.evaluate(() => {
    document.querySelector('.folha-caixa').style.marginTop = '';
  });

  // (b) Com a prévia aberta, um toque do dedo no vazio e um arrasto do dedo não a fecham nem trocam o tipo.
  const [tx, ty] = await naVistaExata(pagina, 3000, 300);
  await tocarPx(pagina, tx, ty);
  await pagina.waitForTimeout(300);
  const [ax, ay] = await naVistaExata(pagina, 3000, 1000);
  const [bx] = await naVistaExata(pagina, 2600, 1000);
  await enviar(pagina, arrastePx(1, 'touch', [ax, ay], [bx, ay]));
  await pagina.waitForTimeout(300);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '41h. o toque e o arrasto do dedo não fecham o "Móvel novo"');
  confere(await escolhaMarcada(pagina, 'Balcão'), '41h. o toque e o arrasto do dedo não trocam o tipo: "Balcão" continua marcado');
  confere((await previaDoMovel(pagina)) !== null, '41h. o toque e o arrasto do dedo não tiram a prévia da vista');

  // (c) Enter cria, e o desenho continua ligado.
  await pagina.keyboard.press('Enter');
  await esperarTexto(pagina, 'Balcão criado.', 10_000).catch(() => {});
  confere(await painelSumiu(pagina), '41h. Enter cria e fecha o painel');
  confere((await textoDaFaixa(pagina)).includes('Balcão criado.'), '41h. Enter põe a faixa "Balcão criado."');
  confere(await desenhoLigado(pagina), '41h. Enter cria e o desenho continua ligado');

  // (d) Prévia aberta e "Desfazer": o painel fecha e a tinta não sobra.
  await riscarNaVista(pagina, CONTORNO_AEREO);
  await esperarPainel(pagina);
  await botaoDaVista(pagina, 'Desfazer').click();
  confere(await painelSumiu(pagina), '41h. "Desfazer" com a prévia aberta fecha o painel');
  confere((await tintasComPontos(pagina)) === 0, '41h. "Desfazer" com a prévia aberta não deixa tinta');

  // (e) Numa divisória, com a prévia aberta, "Ver do outro lado" fecha o painel. Página nova: a anterior sai antes.
  await pagina.close();
  pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel mao divisoria');
  await salaComDivisoria(pagina, { divisoria: true });
  await abrirVistaEm(pagina, -40, -900);
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO);
  await esperarPainel(pagina);
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  confere(await painelSumiu(pagina), '41h. "Ver do outro lado" com a prévia aberta, na divisória, fecha o painel');
  await pagina.close();
});

await bloco('41i a barra não pula: com "Salvar" e com "Salvar alterações", os botões e a folha ficam no mesmo lugar', async (contexto, erros) => {
  const topoDaFolha = (pagina) => pagina.evaluate(() => document.querySelector('.folha-caixa').getBoundingClientRect().top);
  // Os botões da barra do lado e do cabeçalho, e o título, com a posição de cada um; e o título inteiro, sem corte.
  const barraDaVista = (pagina) =>
    pagina.evaluate(() => {
      const caixa = (e) => {
        const r = e.getBoundingClientRect();
        // O nome do projeto ganha o " •" da alteração pendente: a largura dele muda, o começo não.
        return (e.matches('.nome-do-projeto') ? [r.left, r.top] : [r.left, r.top, r.width, r.height]).map(Math.round);
      };
      const p = document.querySelector('section.vista-parede p.titulo-da-vista');
      const span = p?.querySelector('span');
      const pecas = [...document.querySelectorAll('section.vista-parede .croqui-barra button, header.barra-celular button, section.vista-parede p.titulo-da-vista')];
      return {
        lugares: pecas.map(caixa),
        semPe: pecas.filter((e) => !e.closest('.barra-do-pe')).map(caixa),
        texto: (span ?? p)?.textContent.trim() ?? '',
        completo: p?.getAttribute('title') ?? '',
        cortado: span ? span.scrollWidth > span.clientWidth + 1 : false,
      };
    });

  // Um caso: "Salvar" tocado antes de medir (com nada pendente, o cabeçalho tem de dizer "Salvar"); ligar, contornar e
  // criar (ele passa a dizer "Salvar alterações", e a folha não muda de topo); desligar. `divisoria` põe a vista
  // de uma divisória, com "Ver do outro lado" na barra.
  async function caso(rotulo, { tamanho, divisoria, contorno, nome }) {
    const pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, `Desenhar movel barra ${rotulo}`);
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(300);
    if (divisoria) {
      await salaComDivisoria(pagina, { divisoria: true });
      await abrirVistaEm(pagina, -40, -900);
    } else {
      await abrirSalaDeBaixo(pagina, { travada: true });
    }
    await pagina.waitForTimeout(300);
    // A medida travada deixa a alteração pendente: a barra começa com "Salvar alterações", e um toque a põe em "Salvar".
    const pendente = (await botaoSalvarDaVista(pagina, 'Salvar alterações').count()) === 1;
    await botaoSalvarDaVista(pagina, pendente ? 'Salvar alterações' : 'Salvar').click();
    await pagina.waitForTimeout(300);
    confere((await botaoSalvarDaVista(pagina, 'Salvar').count()) === 1, `41i. ${rotulo}: depois do toque em "Salvar", a barra diz "Salvar"`);
    const antes = await topoDaFolha(pagina);
    const barraAntes = await barraDaVista(pagina);

    await ligarDesenho(pagina);
    const ligado = await topoDaFolha(pagina);
    await riscarNaVista(pagina, contorno, { tremor: false });
    await esperarPainel(pagina);
    await botaoDoPainel(pagina, 'Criar').click();
    await esperarTexto(pagina, `${nome} criado.`, 10_000).catch(() => {});
    const criado = await topoDaFolha(pagina);
    // Com o desenho ligado, a barra do lado, o cabeçalho e o título ficam no mesmo lugar. O rodapé fica de fora: ele ganha
    // o "Dedo desligado. Ligar" e se centra de novo.
    const barraLigada = await barraDaVista(pagina);
    confere(
      barraAntes.semPe.length === (divisoria ? 10 : 9) && isDeepStrictEqual(barraLigada.semPe, barraAntes.semPe),
      `41i. ${rotulo}: com o desenho ligado, os botões e o título ficam no mesmo lugar (${JSON.stringify(barraAntes.semPe)} e ${JSON.stringify(barraLigada.semPe)})`,
    );
    confere(
      (await botaoSalvarDaVista(pagina, 'Salvar alterações').count()) === 1,
      `41i. ${rotulo}: depois de criar, a barra diz "Salvar alterações"`,
    );
    if (!divisoria) {
      confere(
        barraAntes.texto === 'Vista de dentro: Cômodo 1' && barraAntes.completo === barraAntes.texto && !barraAntes.cortado,
        `41i. ${rotulo}: "Vista de dentro: Cômodo 1" aparece inteiro (${JSON.stringify({ texto: barraAntes.texto, completo: barraAntes.completo, cortado: barraAntes.cortado })})`,
      );
    }

    await desligarDesenho(pagina);
    const desligado = await topoDaFolha(pagina);
    confere(
      [ligado, criado, desligado].every((t) => Math.abs(t - antes) <= 0.5),
      `41i. ${rotulo}: o topo da folha é o mesmo antes e depois de ligar, criar e desligar (${[antes, ligado, criado, desligado].join(', ')})`,
    );
    const barraDepois = await barraDaVista(pagina);
    confere(
      barraAntes.lugares.length === (divisoria ? 13 : 12) && isDeepStrictEqual(barraDepois.lugares, barraAntes.lugares),
      `41i. ${rotulo}: os botões e o título ficam no mesmo lugar com "Salvar" e com "Salvar alterações" (${JSON.stringify(barraAntes.lugares)} e ${JSON.stringify(barraDepois.lugares)})`,
    );
    await pagina.close();
  }

  const L = { width: 1180, height: 820 };
  const P = { width: 820, height: 1180 };
  await caso('sala 1180 x 820', { tamanho: L, divisoria: false, contorno: CONTORNO_BALCAO_EXATO, nome: 'Balcão' });
  await caso('sala 820 x 1180', { tamanho: P, divisoria: false, contorno: CONTORNO_AEREO, nome: 'Aéreo' });
  await caso('divisória 1180 x 820', { tamanho: L, divisoria: true, contorno: CONTORNO_BALCAO, nome: 'Balcão' });
  await caso('divisória 820 x 1180', { tamanho: P, divisoria: true, contorno: CONTORNO_BALCAO, nome: 'Balcão' });
});

// ---- Blocos 42 a 42d (M3a-2): risco reto dentro de um móvel põe divisória (em pé) ou prateleira (deitada), na tela. ----
const PRIMEIRO_O_NOVO = 'Crie ou cancele o móvel novo primeiro.';
// Divisória em pé no balcão (risco em x 900, de z 250 a 750) e prateleira deitada no vão da esquerda (risco em z 453,5,
// de x 560 a 840).
// Conta da divisória: o risco em x 900 lê entre 893,1 e 900 (o ponteiro é px inteiro, e cada px são 6,9 mm neste zoom).
// Menos 518 da lateral e 9 de meia chapa dá de 366 a 373, e arredonda para 370 (vão de 10 mm). A divisória fica em
// x 888 a 906 (518 + 370; largura 18).
// Conta da prateleira: o risco em z 453,5 lê entre 453,5 e 460,4. O vão começa em 118 (100 dos pés + 18 da base).
// Menos 9 de meia chapa dá de 326,5 a 333,4, e arredonda para 330.
const RISCO_DIVISORIA = [[900, 250], [900, 750]];
const RISCO_PRATELEIRA = [[560, 453.5], [840, 453.5]];
const FRASE_DIVISORIA = 'Divisória com 370 mm livres à esquerda. Desfazer volta atrás.';
const FRASE_PRATELEIRA = 'Prateleira com 330 mm livres embaixo. Desfazer volta atrás.';
// Diagonal a 45 graus: nem em pé nem deitada (a frase do motor é a da recusa).
const RISCO_DIAGONAL = [[700, 200], [900, 400]];
// Risco em pé a 10 mm da lateral do balcão (x 510; a lateral vai de 500 a 518): nenhum vão livre ali.
const RISCO_NA_LATERAL = [[510, 250], [510, 750]];
const RE_DIVISORIA = /^Divisória com \d+(,\d)? mm livres à esquerda\. Desfazer volta atrás\.$/;

// O balcão exato (500 a 1300 mm, 0 a 870) criado com o desenho ligado.
async function criarBalcaoExato(pagina, tipo = 'pen') {
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false, tipo });
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  await esperarTexto(pagina, 'Balcão criado.', 10_000).catch(() => {});
}

// A receita do primeiro móvel do projeto exportado, como texto (para conferir se tem vão dividido e prateleira fixa).
async function receitaDoMovel(pagina) {
  return JSON.stringify(moveisDoProjeto(await exportarProjeto(pagina))[0]?.receita ?? {});
}
const temVaoDividido = (receita) => receita.includes('"partes"');
const temPrateleiraFixa = (receita) => /prateleira_?fixa/i.test(receita);

// As peças desenhadas por cima do móvel (`rect.peca-do-movel`). A imagem da parede não entra na conta: com as portas
// fechadas, a divisória e a prateleira não aparecem nela, e isso está certo. A vista refaz as peças quando o projeto
// muda, então a espera é pelo número.
const contarPecas = (pagina) => pagina.locator('svg.vista-da-parede rect.peca-do-movel').count();
async function esperarPecas(pagina, n) {
  await pagina
    .waitForFunction((n) => document.querySelectorAll('svg.vista-da-parede rect.peca-do-movel').length === n, n, { timeout: 10_000 })
    .catch(() => {});
}

// A primeira peça desenhada cai em x0 e x1 (mm), com 1 px de folga (as bordas vêm de `naVistaExata`).
async function conferirRetanguloDaPeca(pagina, x0, x1, rotulo) {
  const caixa = await pagina.locator('svg.vista-da-parede rect.peca-do-movel').first().boundingBox();
  const [esquerda] = await naVistaExata(pagina, x0, 500);
  const [direita] = await naVistaExata(pagina, x1, 500);
  confere(
    caixa !== null && Math.abs(caixa.x - esquerda) <= 1 && Math.abs(caixa.x + caixa.width - direita) <= 1,
    `42. o retângulo da ${rotulo} está em x ${x0} a ${x1} mm (${caixa ? `${caixa.x} a ${caixa.x + caixa.width} px` : 'sem retângulo'}; ${esquerda} a ${direita} px)`,
  );
}

await bloco('42 divisória e prateleira no balcão', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel pecas');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  confere((await textoDaFaixa(pagina)).includes('Balcão criado.'), '42. o balcão exato sai "Balcão criado."');
  confere((await contarPecas(pagina)) === 0, '42. com só o balcão, nenhuma peça à vista');
  // (i) Com só o balcão, a caixa tem 5 chapas (rodapé, duas laterais, base e uma travessa), e uma é o rodapé.
  await pagina
    .waitForFunction(() => document.querySelectorAll('svg.vista-da-parede g.caixa-dos-moveis rect').length === 5, null, { timeout: 10_000 })
    .catch(() => {});
  confere((await pagina.locator('svg.vista-da-parede g.caixa-dos-moveis rect').count()) === 5, '42. (i) com só o balcão, 5 chapas da caixa à vista');
  confere(
    (await pagina.locator('svg.vista-da-parede g.caixa-dos-moveis rect.chapa-de-frente').count()) === 1,
    '42. (i) uma das chapas da caixa é vista de frente (o rodapé)',
  );

  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false });
  await esperarTexto(pagina, 'Divisória com', 10_000).catch(() => {});
  const faixaDivisoria = (await textoDaFaixa(pagina)).trim();
  confere(faixaDivisoria === FRASE_DIVISORIA, `42. a divisória diz exatamente "${FRASE_DIVISORIA}" (${faixaDivisoria})`);
  confere((await painelDaVista(pagina).count()) === 0, '42. a divisória não abre painel');
  confere(await desenhoLigado(pagina), '42. o desenho segue ligado depois da divisória');
  await esperarPecas(pagina, 1);
  confere((await contarPecas(pagina)) === 1, '42. depois da divisória, 1 peça à vista');
  await conferirRetanguloDaPeca(pagina, 888, 906, 'divisória');

  // A prateleira: a faixa diz 330 (a conta está nos comentários acima).
  await riscarNaVista(pagina, RISCO_PRATELEIRA, { tremor: false });
  await esperarTexto(pagina, 'Prateleira com', 10_000).catch(() => {});
  const faixaPrateleira = (await textoDaFaixa(pagina)).trim();
  confere(faixaPrateleira === FRASE_PRATELEIRA, `42. a prateleira diz exatamente "${FRASE_PRATELEIRA}" (${faixaPrateleira})`);
  await esperarPecas(pagina, 2);
  confere((await contarPecas(pagina)) === 2, '42. depois da prateleira, 2 peças à vista');
  // (ii) e (iii): as pontas da divisória e da prateleira encostam numa chapa da caixa (ou na divisória), a até 1 px.
  const geo = await pagina.evaluate(() => {
    const caixas = (sel) =>
      [...document.querySelectorAll(sel)].map((e) => {
        const r = e.getBoundingClientRect();
        return { x0: r.left, x1: r.right, y0: r.top, y1: r.bottom };
      });
    return { pecas: caixas('svg.vista-da-parede rect.peca-do-movel'), caixa: caixas('svg.vista-da-parede g.caixa-dos-moveis rect') };
  });
  const pxPerto = (a, b) => Math.abs(a - b) <= 1;
  const sobrepoeX = (a, b) => a.x0 < b.x1 && b.x0 < a.x1;
  const sobrepoeY = (a, b) => a.y0 < b.y1 && b.y0 < a.y1;
  const divisoria = geo.pecas.find((p) => p.y1 - p.y0 > p.x1 - p.x0);
  const prateleira = geo.pecas.find((p) => p.x1 - p.x0 > p.y1 - p.y0);
  confere(!!divisoria && !!prateleira, '42. (ii) há uma divisória (em pé) e uma prateleira (deitada) à vista');
  if (divisoria) {
    confere(
      geo.caixa.some((k) => pxPerto(k.y1, divisoria.y0) && sobrepoeX(k, divisoria)),
      '42. (ii) a ponta de cima da divisória encosta numa chapa da caixa, a até 1 px',
    );
    confere(
      geo.caixa.some((k) => pxPerto(k.y0, divisoria.y1) && sobrepoeX(k, divisoria)),
      '42. (ii) a ponta de baixo da divisória encosta numa chapa da caixa, a até 1 px',
    );
  }
  if (prateleira) {
    const alvos = divisoria ? [...geo.caixa, divisoria] : geo.caixa;
    for (const [ponta, nome] of [[prateleira.x0, 'da esquerda'], [prateleira.x1, 'da direita']]) {
      confere(
        alvos.some((k) => (pxPerto(k.x0, ponta) || pxPerto(k.x1, ponta)) && sobrepoeY(k, prateleira)),
        `42. (iii) a ponta ${nome} da prateleira encosta numa chapa da caixa ou na divisória, a até 1 px`,
      );
    }
  }
  await pagina.waitForTimeout(300);
  await pagina.screenshot({ path: join(CAPTURAS, 'parede-42-pecas.png') });

  const receita = await receitaDoMovel(pagina);
  confere(
    moveisDoProjeto(await exportarProjeto(pagina)).length === 1 && temVaoDividido(receita) && temPrateleiraFixa(receita),
    '42. o projeto exportado tem 1 móvel com vão dividido e prateleira fixa',
  );
  await botaoDaVista(pagina, 'Desfazer').click();
  await esperarPecas(pagina, 1);
  // Depois do primeiro "Desfazer", 1 peça (a divisória) à vista; a imagem não muda, e isso está certo.
  confere((await contarPecas(pagina)) === 1, '42. "Desfazer" uma vez: 1 peça à vista');
  // (a) Logo depois desse "Desfazer", a faixa não traz mais a frase da prateleira (antes de qualquer exportação, que
  // troca de tela).
  confere(
    !(await textoDaFaixa(pagina)).includes('Prateleira com'),
    '42. logo depois do "Desfazer" da prateleira, a faixa não diz mais "Prateleira com"',
  );
  // (b) Refazer: com o desenho ligado, a diagonal recusada põe a frase na faixa; "Refazer" tira a frase e volta a
  // prateleira (2 peças). Depois, "Desfazer" de novo, e o bloco segue como estava.
  // A exportação foi à Planta e voltou: o desenho ligado é da vista, então volta desligado (certo). Liga de novo.
  if (!(await desenhoLigado(pagina))) await ligarDesenho(pagina);
  await riscarNaVista(pagina, RISCO_DIAGONAL, { tremor: false });
  await pagina.waitForTimeout(300);
  confere(
    (await textoDaFaixa(pagina)).includes('Risque mais em pé ou mais deitado.'),
    '42. (b) a diagonal, com o desenho ligado, põe "Risque mais em pé ou mais deitado." na faixa',
  );
  await botaoDaVista(pagina, /^Refazer/).click();
  await esperarPecas(pagina, 2);
  confere(
    !(await textoDaFaixa(pagina)).includes('Risque mais em pé ou mais deitado.'),
    '42. (b) "Refazer" tira a frase da diagonal da faixa',
  );
  confere((await contarPecas(pagina)) === 2, '42. (b) "Refazer" volta a prateleira: 2 peças à vista');
  await botaoDaVista(pagina, 'Desfazer').click();
  await esperarPecas(pagina, 1);
  const depois1 = await receitaDoMovel(pagina);
  confere(temVaoDividido(depois1) && !temPrateleiraFixa(depois1), '42. "Desfazer" uma vez tira só a prateleira');
  await botaoDaVista(pagina, 'Desfazer').click();
  await esperarPecas(pagina, 0);
  confere((await contarPecas(pagina)) === 0, '42. outro "Desfazer": nenhuma peça à vista');
  const depois2 = await exportarProjeto(pagina);
  confere(!temVaoDividido(await receitaDoMovel(pagina)), '42. outro "Desfazer" tira só a divisória');
  confere(moveisDoProjeto(depois2).length === 1, '42. o móvel fica depois dos dois "Desfazer"');
});

await bloco('42b recusas: risco reto com o "Móvel novo" aberto, diagonal e risco na lateral', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel recusas pecas');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);

  // Com o "Móvel novo" aberto (um contorno à direita, fora do balcão), o risco reto dentro do balcão é recusado.
  await riscarNaVista(pagina, CONTORNO_DIREITA);
  await esperarPainel(pagina);
  const previaAntes = await previaDoMovel(pagina);
  confere(previaAntes !== null, '42b. antes da recusa, a prévia do "Móvel novo" está na tela');
  const desfazerAntes = await estadoDoDesfazerDaVista(pagina);
  confere(
    desfazerAntes.length === 1 && (desfazerAntes[0].rotulo ?? '').trim() !== '',
    `42b. o "Desfazer" tem nome (aria-label) antes da recusa (${JSON.stringify(desfazerAntes)})`,
  );
  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false });
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes(PRIMEIRO_O_NOVO), `42b. com "Móvel novo" aberto, o painel diz "${PRIMEIRO_O_NOVO}"`);
  const previaDepois = await previaDoMovel(pagina);
  confere(previaDepois !== null, '42b. depois da recusa, a prévia do "Móvel novo" continua na tela');
  confere(!previaMudou(previaAntes, previaDepois), '42b. a prévia do "Móvel novo" fica igual');
  const desfazerDepois = await estadoDoDesfazerDaVista(pagina);
  confere(
    desfazerDepois[0]?.rotulo === desfazerAntes[0]?.rotulo,
    `42b. o aria-label do "Desfazer" não muda com a recusa ("${desfazerAntes[0]?.rotulo}" -> "${desfazerDepois[0]?.rotulo}")`,
  );
  confere(
    JSON.stringify(desfazerDepois) === JSON.stringify(desfazerAntes),
    '42b. o "Desfazer" não muda com a recusa',
  );
  confere((await contarPecas(pagina)) === 0, '42b. a recusa do "Móvel novo" não põe peça à vista');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // Diagonal: nem em pé nem deitada.
  await riscarNaVista(pagina, RISCO_DIAGONAL, { tremor: false });
  await pagina.waitForTimeout(300);
  confere(
    (await textoDaFaixa(pagina)).includes('Risque mais em pé ou mais deitado.'),
    '42b. a diagonal a 45 graus dá "Risque mais em pé ou mais deitado."',
  );
  confere((await contarPecas(pagina)) === 0, '42b. a diagonal não põe peça à vista');

  // Risco na lateral do balcão: a frase do motor aparece (a de `MSG_VAO`, exata), e o projeto exportado é igual ao de antes.
  // Exportar vai à planta e volta, e isso desliga o desenho: por isso o desenho volta a ligar depois da leitura.
  // O projeto inteiro é comparado, sem tirar campo nenhum: o `meta` tem os contadores de móvel e de ambiente, e a recusa
  // não deve mexer neles.
  const projetoAntes = JSON.stringify(await exportarProjeto(pagina));
  if (!(await desenhoLigado(pagina))) await ligarDesenho(pagina);
  await riscarNaVista(pagina, RISCO_NA_LATERAL, { tremor: false });
  await pagina.waitForTimeout(300);
  const faixaLateral = (await textoDaFaixa(pagina)).trim();
  confere(
    faixaLateral === 'Risque dentro de um vão livre do móvel.',
    `42b. o risco na lateral dá exatamente a frase do motor "Risque dentro de um vão livre do móvel." (${faixaLateral})`,
  );
  confere(
    JSON.stringify(await exportarProjeto(pagina)) === projetoAntes,
    '42b. o projeto exportado inteiro é igual ao de antes do risco na lateral',
  );
});

await bloco('42c a faixa ao ligar: sem móvel, o contorno; com um balcão, o texto longo; o layout não muda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel faixa pecas');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  // A sala é desenhada com a caneta: a frase certa é a com caneta.
  confere((await textoDaFaixa(pagina)).trim() === CONTORNE_CANETA, `42c. sem móvel, ligar põe exatamente "${CONTORNE_CANETA}"`);
  await criarBalcaoExato(pagina);
  await desligarDesenho(pagina);
  const faixaDesligada = await textoDaFaixa(pagina);
  confere(
    !temPedido(faixaDesligada),
    '42c. desligar tira a faixa do pedido',
  );
  await ligarDesenho(pagina);
  confere((await textoDaFaixa(pagina)).trim() === CONTORNE_CANETA_COM_MOVEL, `42c. com um balcão na parede, com a caneta já usada, ligar põe exatamente "${CONTORNE_CANETA_COM_MOVEL}"`);

  // Layout: a folha tem a mesma altura com a frase longa e sem ela, e nenhum botão da barra fica sob a faixa.
  for (const tamanho of [{ width: 1180, height: 820 }, { width: 820, height: 1180 }]) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(300);
    const alturaDaFolha = () => pagina.evaluate(() => document.querySelector('.folha-caixa').getBoundingClientRect().height);
    const comFraseLonga = await alturaDaFolha();
    const cobertos = await pagina.evaluate(() => {
      const faixa = document.querySelector('.faixas-folha')?.getBoundingClientRect();
      if (!faixa) return -1;
      return [...document.querySelectorAll('section.vista-parede button')].filter((b) => {
        const r = b.getBoundingClientRect();
        return r.height > 0 && r.left < faixa.right && r.right > faixa.left && r.top < faixa.bottom && r.bottom > faixa.top;
      }).length;
    });
    confere(cobertos === 0, `42c. ${rotulo}: nenhum botão da barra fica sob a faixa (${cobertos})`);
    confere((await textoDaFaixa(pagina)).includes(CONTORNE_CANETA_COM_MOVEL), `42c. ${rotulo}: com o desenho ligado, a faixa tem o pedido com a caneta à vista`);
    await desligarDesenho(pagina);
    confere(!temPedido(await textoDaFaixa(pagina)), `42c. ${rotulo}: ao desligar, a faixa tira o pedido`);
    const semFrase = await alturaDaFolha();
    confere(Math.abs(comFraseLonga - semFrase) <= 0.5, `42c. ${rotulo}: a folha tem a mesma altura com a frase longa (${comFraseLonga}) e sem ela (${semFrase})`);
    await ligarDesenho(pagina);
  }
});

await bloco('42d dedo: com o desenho ligado e sem caneta vista, o dedo risca a divisória do mesmo jeito', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel dedo pecas');
  // A sala é desenhada com o mouse, como o 41c faz: nenhuma caneta é vista, e "Desenhar com o dedo" segue ligado.
  await abrirSalaDeBaixo(pagina, { travada: true, tipo: 'mouse' });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina, 'touch');
  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false, tipo: 'touch' });
  await esperarTexto(pagina, 'Divisória com', 10_000).catch(() => {});
  confere(RE_DIVISORIA.test((await textoDaFaixa(pagina)).trim()), '42d. o dedo põe a divisória e a faixa diz a medida');
  confere((await painelDaVista(pagina).count()) === 0, '42d. o dedo não abre painel');
  confere(temVaoDividido(await receitaDoMovel(pagina)), '42d. o projeto tem o vão dividido feito pelo dedo');
});

// 42e: a câmera ampliada, a recusa dentro do painel da porta em 820 x 1180, e o "Ver do outro lado" tirando a faixa.
await bloco('42e câmera ampliada, recusa dentro do painel e outro lado', async (contexto, erros) => {
  // (a) Sala de baixo travada, desenho ligado, balcão exato e divisória exata. A vista amplia pela pinça (como no 41d):
  // o retângulo da divisória segue em x 888 a 906 mm, a 1 px (`naVistaExata`, por `conferirRetanguloDaPeca`).
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desenhar movel ampliada pecas');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false });
  await esperarPecas(pagina, 1);
  confere((await contarPecas(pagina)) === 1, '42e. (a) a divisória está à vista antes de ampliar');
  const escalaAntes = escalaDe(await transformacaoDaVista(pagina));
  // A divisória tem 18 mm: a vista amplia até ela ter 40 px ou mais (no máximo 6 pinças, como no 41d).
  for (let i = 0; i < 6 && 18 * escalaDe(await transformacaoDaVista(pagina)) < 40; i++) {
    await pincaNaVista(pagina);
    await pagina.waitForTimeout(200);
  }
  const escalaDepois = escalaDe(await transformacaoDaVista(pagina));
  confere(escalaDepois > escalaAntes, `42e. (a) a pinça amplia a vista (${escalaAntes} para ${escalaDepois} px por mm)`);
  await conferirRetanguloDaPeca(pagina, 888, 906, 'divisória ampliada');

  // (b) Em 820 x 1180, sala com porta (a porta fica em x 2000 a 2900 mm) e um balcão exato que não toca a porta. Desligado
  // o desenho, um toque do dedo na porta abre o painel, sem digitar nada; depois, ligar o desenho. Se o desenho fecha o
  // painel, o dedo toca a porta de novo (a caneta já foi vista, no balcão). Se nem assim o painel e o desenho ficam
  // juntos, usa-se o "Móvel novo" aberto, que tem a mesma recusa dentro do painel.
  const porta = await paginaNova(contexto, erros);
  await novoProjeto(porta, 'Desenhar movel painel recusa pecas');
  await porta.setViewportSize({ width: 820, height: 1180 });
  await porta.waitForTimeout(300);
  await salaComAbertura(porta, 'Porta', 0);
  await ligarDesenho(porta);
  await criarBalcaoExato(porta);
  confere((await textoDaFaixa(porta)).includes('Balcão criado.'), '42e. (b) o balcão exato sai "Balcão criado." em 820 x 1180');
  const abertoComPorta = async () =>
    (await painelDaVista(porta).count()) === 1 &&
    (await porta.locator('section[aria-label="Porta na parede"]').count()) === 1;
  await desligarDesenho(porta);
  await tocarCorpoDaAbertura(porta);
  await porta.waitForTimeout(400);
  const abriuSemDesenho = await abertoComPorta();
  await ligarDesenho(porta);
  await porta.waitForTimeout(400);
  let caminho = 'C (Móvel novo aberto)';
  if (abriuSemDesenho && (await abertoComPorta())) {
    caminho = 'A (painel da porta com o desenho ligado)';
  } else {
    await tocarCorpoDaAbertura(porta);
    await porta.waitForTimeout(400);
    if (await abertoComPorta()) {
      caminho = 'B (dedo na porta depois da caneta)';
    } else {
      await riscarNaVista(porta, CONTORNO_DIREITA);
      await esperarPainel(porta);
    }
  }
  console.log(`  42e. (b) caminho: ${caminho}`);
  await riscarNaVista(porta, RISCO_DIAGONAL, { tremor: false });
  await porta.waitForTimeout(300);
  confere(
    (await textoDoPainel(porta)).includes('Risque mais em pé ou mais deitado.'),
    `42e. (b, ${caminho}) a diagonal dentro do balcão mostra, dentro do painel, "Risque mais em pé ou mais deitado."`,
  );
  confere((await painelDaVista(porta).count()) === 1, `42e. (b, ${caminho}) o painel continua aberto depois da diagonal`);
  if (caminho !== 'C (Móvel novo aberto)') {
    confere(await abertoComPorta(), `42e. (b, ${caminho}) o painel continua sendo o da porta`);
  }

  // (c) Numa parede com outro lado (a divisória, como no 41g): com a faixa da diagonal à vista, "Ver do outro lado" a tira.
  const outro = await paginaNova(contexto, erros);
  await novoProjeto(outro, 'Desenhar movel outro lado pecas');
  await salaComDivisoria(outro, { divisoria: true });
  await abrirVistaEm(outro, -40, -900);
  await ligarDesenho(outro);
  await criarBalcaoExato(outro);
  await riscarNaVista(outro, RISCO_DIAGONAL, { tremor: false });
  await outro.waitForTimeout(300);
  confere(
    (await textoDaFaixa(outro)).includes('Risque mais em pé ou mais deitado.'),
    '42e. (c) a diagonal põe a frase na faixa, antes de "Ver do outro lado"',
  );
  await outro.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await doisQuadros(outro);
  await outro.waitForTimeout(300);
  confere(
    !(await textoDaFaixa(outro)).includes('Risque mais em pé ou mais deitado.'),
    '42e. (c) "Ver do outro lado" tira a frase da diagonal da faixa',
  );
});

// ---- Blocos 43 a 43f (M3b-1, a parte 2): tocar no móvel da parede abre o painel dele, corrige a medida e não perde
// a medida digitada. Os ajudantes ficam aqui, antes do primeiro bloco que os usa. ----

// As cotas de um tipo do móvel tocado (`data-cota-do-movel`), da esquerda para a direita: o valor e o centro do texto.
async function cotasDoMovel(pagina, qual) {
  const lista = await pagina.$$eval(
    `section.vista-parede g.cotas-do-movel g.cota[data-cota-do-movel="${qual}"] text.cota-valor`,
    (els) =>
      els.map((e) => {
        const r = e.getBoundingClientRect();
        return { texto: e.textContent, x: r.left + r.width / 2, y: r.top + r.height / 2 };
      }),
  );
  return lista
    .map((c) => ({ ...c, valor: Number(c.texto.replace(',', '.').replace(/[^0-9.-]/g, '')) }))
    .sort((a, b) => a.x - b.x);
}

// O número que o campo do painel mostra (o texto do `strong`), ou NaN.
const numeroDoCampo = async (pagina, nome) => Number((await valorDoCampo(pagina, nome)).replace(',', '.'));

// Há o teclado da medida na tela (o grupo "Teclado da medida")?
const temTeclado = async (pagina) => (await pagina.getByRole('group', { name: 'Teclado da medida' }).count()) > 0;

// O balcão exato numa sala de 4000 mm travada, com a vista aberta e o desenho desligado (criado pelo contorno exato).
async function balcaoNaSala(pagina) {
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  await desligarDesenho(pagina);
}

// Toca no meio do balcão (500 a 1300 mm, de 0 a 870 mm) e espera o painel dele.
async function tocarNoBalcao(pagina) {
  await tocarNaVista(pagina, 900, 400);
  await esperarPainel(pagina);
}

// O móvel único do projeto exportado: a largura (soma das larguras dos trechos, em mm) e a translação (em mm).
function dadosDoMovel(projeto) {
  const moveis = moveisDoProjeto(projeto);
  const m = moveis[0];
  const largura = (m?.receita?.trechos ?? []).reduce((soma, t) => soma + (t.caixa?.largura ?? 0), 0);
  return { quantos: moveis.length, largura, translacao: m?.posicao?.translacao ?? null };
}

await bloco('43 tocar no balcão abre o painel dele, com as cotas e sem teclado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Painel do balcao');
  await balcaoNaSala(pagina);
  const antes = dadosDoMovel(await exportarProjeto(pagina));
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
  confere(antes.quantos === 1 && Math.abs(antes.largura - 800) <= 1, `43. o balcão criado tem 800 mm no projeto (${antes.largura})`);

  await tocarNoBalcao(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `43. tocar no balcão abre o painel "Balcão" (${await tituloDoPainel(pagina)})`);
  const texto = await textoDoPainel(pagina);
  for (const [nome, valor] of [
    ['Do canto esquerdo', 500],
    ['Do canto direito', 2700],
    ['Largura', 800],
    ['Altura', 870],
  ]) {
    const v = await numeroDoCampo(pagina, nome);
    confere(Math.abs(v - valor) <= 1, `43. o campo "${nome}" mostra ${valor} (${v})`);
  }
  const profundidade = await numeroDoCampo(pagina, 'Profundidade');
  confere(Number.isFinite(profundidade) && profundidade > 0, `43. o campo "Profundidade" tem um número (${profundidade})`);
  confere(!(await temTeclado(pagina)), '43. sem campo ativo, sem teclado');
  const material = painelDaVista(pagina).getByText('Material a definir no Windows antes do corte.', { exact: true });
  const caixaMaterial = await material.boundingBox();
  confere(
    texto.includes('Material a definir no Windows antes do corte.') && caixaMaterial !== null && caixaMaterial.y + caixaMaterial.height <= 820,
    '43. "Material a definir no Windows antes do corte." à vista, sem rolar',
  );
  confere(!texto.includes('padrão construtivo não indica'), '43. nenhuma frase "padrão construtivo não indica"');

  // As quatro cotas do móvel, com o valor de cada uma (a conta: 500 + 800 + 2700 = 4000).
  const esperadas = { 'canto-esquerdo': 500, largura: 800, 'canto-direito': 2700, altura: 870 };
  const quais = await pagina.$$eval('section.vista-parede g.cotas-do-movel g.cota[data-cota-do-movel]', (els) =>
    els.map((e) => e.getAttribute('data-cota-do-movel')),
  );
  confere(
    isDeepStrictEqual([...quais].sort(), Object.keys(esperadas).sort()),
    `43. há 4 cotas do móvel: canto-esquerdo, largura, canto-direito, altura (${quais.join(', ')})`,
  );
  for (const [qual, valor] of Object.entries(esperadas)) {
    const cotas = await cotasDoMovel(pagina, qual);
    confere(
      cotas.length === 1 && Math.abs(cotas[0].valor - valor) <= 1,
      `43. a cota "${qual}" mostra ${valor} (${cotas.map((c) => c.texto).join(' | ')})`,
    );
  }

  // Tocar na cota da largura dá foco ao campo Largura e mostra o teclado.
  const [larg] = await cotasDoMovel(pagina, 'largura');
  await tocarPx(pagina, larg.x, larg.y);
  await pagina.waitForTimeout(300);
  confere((await campoAtivo(pagina)).includes('Largura'), `43. tocar na cota largura dá foco ao campo Largura (${await campoAtivo(pagina)})`);
  confere(await temTeclado(pagina), '43. com o foco na largura, o teclado aparece');

  // Digita 900 e "Confirmar": a faixa, o painel, as cotas e o projeto exportado.
  await digitarNoTeclado(pagina, '900');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '43. "Confirmar" fecha o painel');
  const faixa = (await avisoDaFolha(pagina)) ?? '';
  confere(faixa.startsWith('Balcão corrigido.'), `43. a faixa começa com "Balcão corrigido." (${faixa})`);
  confere((await pagina.locator('section.vista-parede g.cotas-do-movel g.cota').count()) === 0, '43. as cotas do móvel somem com o painel fechado');
  const depois = dadosDoMovel(await exportarProjeto(pagina));
  confere(depois.quantos === 1 && Math.abs(depois.largura - 900) <= 1, `43. o projeto exportado tem a largura 900 (${depois.largura})`);
  confere(
    Math.abs(depois.translacao[0] - antes.translacao[0]) <= 1 && Math.abs(depois.translacao[1] - antes.translacao[1]) <= 1,
    `43. o móvel fica no mesmo canto esquerdo (translação ${JSON.stringify(antes.translacao)} e ${JSON.stringify(depois.translacao)})`,
  );

  // "Desfazer" uma vez volta a 800, no projeto exportado.
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  const volta = dadosDoMovel(await exportarProjeto(pagina));
  confere(Math.abs(volta.largura - 800) <= 1, `43. "Desfazer" uma vez volta a 800 no projeto (${volta.largura})`);
});

await bloco('43b canto direito: 100 no canto direito põe 3100 no esquerdo; Confirmar grava; sem mudança, Confirmar não faz passo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Canto direito balcao');
  await balcaoNaSala(pagina);
  const inicial = dadosDoMovel(await exportarProjeto(pagina));
  await tocarNoBalcao(pagina);
  // F é a medida da parede: canto esquerdo, largura e canto direito, lidos ao abrir (a parede travada pode ter 4001 mm).
  const esquerdoAoAbrir = await numeroDoCampo(pagina, 'Do canto esquerdo');
  const F = esquerdoAoAbrir + (await numeroDoCampo(pagina, 'Largura')) + (await numeroDoCampo(pagina, 'Do canto direito'));
  await campoDoPainel(pagina, 'Do canto direito').click();
  await digitarNoTeclado(pagina, '100');
  confere((await numeroDoCampo(pagina, 'Do canto direito')) === 100, `43b. o canto direito mostra 100 (${await valorDoCampo(pagina, 'Do canto direito')})`);
  const esquerdoDigitando = await numeroDoCampo(pagina, 'Do canto esquerdo');
  confere(
    esquerdoDigitando === F - 800 - 100,
    `43b. digitar 100 no canto direito põe F - 800 - 100 (${F - 900}) no esquerdo (${esquerdoDigitando}; F = ${F})`,
  );
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '43b. "Confirmar" fecha o painel');
  const movido = dadosDoMovel(await exportarProjeto(pagina));
  const deslocamento = Math.hypot(movido.translacao[0] - inicial.translacao[0], movido.translacao[1] - inicial.translacao[1]);
  confere(
    Math.abs(deslocamento - Math.abs(esquerdoDigitando - esquerdoAoAbrir)) <= 0.05,
    `43b. no projeto, o móvel anda a diferença dos dois esquerdos, ${esquerdoDigitando - esquerdoAoAbrir} mm (${deslocamento.toFixed(2)})`,
  );
  confere(movido.quantos === 1 && Math.abs(movido.largura - 800) <= 1, `43b. no projeto, a largura continua 800 (${movido.largura})`);

  // Tocar de novo no balcão (agora de 3100 a 3900 mm): 3100 no esquerdo e 100 no direito.
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
  await tocarNaVista(pagina, 3500, 400);
  await esperarPainel(pagina);
  const esquerdoDepois = await numeroDoCampo(pagina, 'Do canto esquerdo');
  confere(esquerdoDepois === esquerdoDigitando, `43b. ao tocar de novo, o esquerdo mostra o MESMO número de antes (${esquerdoDepois}; era ${esquerdoDigitando})`);
  confere((await numeroDoCampo(pagina, 'Do canto direito')) === 100, `43b. ao tocar de novo, o direito mostra 100 (${await valorDoCampo(pagina, 'Do canto direito')})`);

  // "Confirmar" sem mudar nada fecha o painel sem passo: o "Desfazer" da vista fica como estava, e o projeto também.
  const desfazerAntes = await estadoDoDesfazerDaVista(pagina);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '43b. "Confirmar" sem mudança fecha o painel');
  confere(
    isDeepStrictEqual(await estadoDoDesfazerDaVista(pagina), desfazerAntes),
    '43b. "Confirmar" sem mudança não põe passo (o "Desfazer" da vista fica igual)',
  );
  confere(isDeepStrictEqual(dadosDoMovel(await exportarProjeto(pagina)), movido), '43b. o projeto não muda com o "Confirmar" sem mudança');
});

// 43c: um caso por recusa. Em cada um, o projeto exportado não muda e o número digitado continua no campo.
await bloco('43c largura 5000: a frase do motor aparece dentro do painel, que fica aberto, e o projeto não muda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa largura');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '5000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const erro = await erroDoPainel(pagina);
  confere(erro.length > 0, `43c. a largura 5000 mostra a frase do motor dentro do painel (${erro})`);
  confere((await painelDaVista(pagina).count()) === 1, '43c. o painel fica aberto depois da recusa');
  confere((await numeroDoCampo(pagina, 'Largura')) === 5000, `43c. o 5000 continua no campo Largura (${await valorDoCampo(pagina, 'Largura')})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '43c. o projeto exportado não muda');
});

await bloco('43c com medida digitada, tocar no vazio não perde a medida', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa vazio');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  const vazio = await pontoVazioDaVista(pagina);
  confere(vazio !== null, '43c. há um ponto vazio na vista');
  if (vazio) await tocarPx(pagina, vazio[0], vazio[1]);
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1, '43c. o toque no vazio não fecha o painel do balcão');
  // A regra da casa é calada (bloco 24): o toque no vazio não põe recado nenhum.
  confere(
    (await recadoDoPainel(pagina)) === '',
    `43c. não há recado no toque no vazio (painel: "${await recadoDoPainel(pagina)}"; faixa: "${(await avisoDaFolha(pagina)) ?? ''}")`,
  );
  confere(
    (await campoAtivo(pagina)).includes('Largura') && (await numeroDoCampo(pagina, 'Largura')) === 900,
    `43c. o 900 continua no campo Largura (${await valorDoCampo(pagina, 'Largura')})`,
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '43c. o projeto exportado não muda (vazio)');
});

await bloco('43c com medida digitada, tocar na porta não perde a medida', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa porta');
  await salaComAbertura(pagina, 'Porta', 0);
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  await desligarDesenho(pagina);
  const antes = await exportarProjeto(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await tocarCorpoDaAbertura(pagina);
  await pagina.waitForTimeout(300);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `43c. o toque na porta não troca o painel do balcão (${await tituloDoPainel(pagina)})`);
  confere((await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO), `43c. o recado aparece ao tocar na porta (${await recadoDoPainel(pagina)})`);
  confere((await numeroDoCampo(pagina, 'Largura')) === 900, `43c. o 900 continua no campo Largura (${await valorDoCampo(pagina, 'Largura')})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '43c. o projeto exportado não muda (porta)');
});

await bloco('43c com medida digitada, tocar noutro móvel não perde a medida', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa outro movel');
  await balcaoNaSala(pagina);
  // Um segundo balcão, à direita (2500 a 3300 mm), com "Criar".
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_DIREITA, { tremor: false });
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  await esperarTexto(pagina, 'Balcão criado.', 10_000).catch(() => {});
  await desligarDesenho(pagina);
  const antes = await exportarProjeto(pagina);
  confere(moveisDoProjeto(antes).length === 2, `43c. há dois móveis antes do teste (${moveisDoProjeto(antes).length})`);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await tocarNaVista(pagina, 2900, 400);
  await pagina.waitForTimeout(300);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `43c. o toque no outro balcão não troca o painel (${await tituloDoPainel(pagina)})`);
  confere((await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO), `43c. o recado aparece ao tocar no outro móvel (${await recadoDoPainel(pagina)})`);
  confere((await numeroDoCampo(pagina, 'Largura')) === 900, `43c. o 900 continua no campo Largura (${await valorDoCampo(pagina, 'Largura')})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '43c. o projeto exportado não muda (outro móvel)');
});

await bloco('43c com medida digitada, "Salvar alterações" recusa e o painel fica', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa salvar');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1 && (await tituloDoPainel(pagina)) === 'Balcão', '43c. "Salvar alterações" mantém o painel do balcão');
  confere((await recadoDoPainel(pagina)).includes(MSG_SALVAR_ANTES), `43c. o recado "${MSG_SALVAR_ANTES}" aparece (${await recadoDoPainel(pagina)})`);
  confere((await numeroDoCampo(pagina, 'Largura')) === 900, `43c. o 900 continua no campo Largura (${await valorDoCampo(pagina, 'Largura')})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '43c. o projeto exportado não muda (salvar)');
});

await bloco('43c largura estimada: o campo do canto direito sai em cinza, e a frase da planta aparece', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa estimada');
  await abrirSalaDeBaixo(pagina, { travada: false });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  await desligarDesenho(pagina);
  await tocarNoBalcao(pagina);
  const cinza = await painelDaVista(pagina)
    .locator('button.campo-medida')
    .filter({ hasText: 'Do canto direito (mm)' })
    .locator('.painel-cinza')
    .count();
  confere(cinza === 1, '43c. o campo "Do canto direito" sai em cinza com a largura estimada');
  await campoDoPainel(pagina, 'Do canto direito').click();
  await pagina.waitForTimeout(200);
  confere(
    (await textoDoPainel(pagina)).includes('Confira a largura desta parede na planta antes de medir pelo canto direito.'),
    '43c. a frase da planta aparece ao tocar no canto direito',
  );
  confere((await botaoDoPainel(pagina, 'Ir para a planta').count()) === 1, '43c. "Ir para a planta" aparece');
});

// 43d, 43e e 43f (M3b-1, a parte 2): o aéreo, o layout com o teclado e a caneta com o painel do balcão aberto.
// Contorno que passa do pé-direito (2700 mm): de 1900 a 2850 mm de altura.
const CONTORNO_ACIMA_DO_PE = [[500, 2850], [1300, 2850], [1300, 1900], [500, 1900], [500, 2850]];

await bloco('43d aéreo: "Do piso" no painel, cotas abaixo da base, corrigir "Do piso" sobe o móvel no projeto', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aereo do piso');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_AEREO, { tremor: false, noPixel: true });
  await esperarPainel(pagina);
  if (!(await escolhaMarcada(pagina, 'Aéreo'))) {
    await painelDaVista(pagina).getByRole('button', { name: 'Aéreo', exact: true }).click();
  }
  confere(await escolhaMarcada(pagina, 'Aéreo'), '43d. o contorno na altura põe "Aéreo" marcado (ou o tipo é trocado no painel)');
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '43d. "Criar" fecha o painel do aéreo');
  await desligarDesenho(pagina);
  // Exportar troca de aba e volta à vista sem o painel: o "antes" do projeto sai aqui, antes de tocar no aéreo.
  const antes = dadosDoMovel(await exportarProjeto(pagina));
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });

  await tocarNaVista(pagina, 1900, 1800);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Aéreo'), `43d. tocar no aéreo abre o painel "Aéreo" (${await tituloDoPainel(pagina)})`);
  const doPiso = await numeroDoCampo(pagina, 'Do piso');
  confere(Math.abs(doPiso - 1450) <= 1, `43d. o campo "Do piso" mostra 1450 (${doPiso})`);
  confere((await cotasDoMovel(pagina, 'do-piso')).length === 1, '43d. existe a cota do-piso');
  // As cotas horizontais ficam abaixo da base do móvel selecionado (a borda de baixo do contorno, na tela).
  const caixaBase = await pagina.locator('section.vista-parede rect.item-selecionado').boundingBox();
  confere(caixaBase !== null, '43d. o contorno do aéreo fica selecionado na vista');
  const fundo = caixaBase ? caixaBase.y + caixaBase.height : NaN;
  for (const qual of ['canto-esquerdo', 'largura', 'canto-direito']) {
    const cotas = await cotasDoMovel(pagina, qual);
    confere(
      cotas.length === 1 && cotas[0].y > fundo,
      `43d. a cota "${qual}" fica abaixo da base (y ${cotas.map((c) => c.y.toFixed(1)).join(', ')}; base ${fundo.toFixed(1)})`,
    );
  }

  await campoDoPainel(pagina, 'Do piso').click();
  await digitarNoTeclado(pagina, '1500');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '43d. "Confirmar" fecha o painel do aéreo');
  const faixa = (await avisoDaFolha(pagina)) ?? '';
  confere(faixa.startsWith('Aéreo corrigido.'), `43d. a faixa começa com "Aéreo corrigido." (${faixa})`);
  const depois = dadosDoMovel(await exportarProjeto(pagina));
  const subiu = depois.translacao[2] - antes.translacao[2];
  confere(
    Math.abs(subiu - 50) <= 1,
    `43d. "Do piso" 1500 sobe o móvel 50 mm no projeto (translação Z de ${antes.translacao[2]} para ${depois.translacao[2]} mm)`,
  );
});

await bloco('43d aviso na lista: um móvel que passa do pé-direito mostra o aviso em ul.painel-lista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aviso pe-direito');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_ACIMA_DO_PE, { tremor: false });
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '43d. "Criar" fecha o painel do móvel que passa do pé-direito');
  await desligarDesenho(pagina);
  await tocarNaVista(pagina, 900, 2300);
  await esperarPainel(pagina);
  const avisos = await painelDaVista(pagina).locator('ul.painel-lista li').allInnerTexts();
  confere(
    avisos.some((t) => t.includes('do pé-direito')),
    `43d. o móvel que passa do pé-direito mostra o aviso "do pé-direito" em ul.painel-lista (${avisos.join(' | ') || 'nenhum'})`,
  );
});

await bloco('43d aviso na lista: um móvel na frente de uma janela mostra o aviso em ul.painel-lista', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aviso janela');
  await salaComAbertura(pagina, 'Janela', 0);
  // A janela da vista: distância, largura, peitoril e altura, lidas das cotas (como em `tocarCorpoDaAbertura`).
  const d = (await cotasDe(pagina, 'trecho'))[0].valor;
  const l = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  const p = (await cotasDe(pagina, 'abertura-peitoril'))[0]?.valor ?? 0;
  const h = (await cotasDe(pagina, 'abertura-altura'))[0].valor;
  await ligarDesenho(pagina);
  // Um móvel que cobre a metade de cima da janela e passa 100 mm para cada lado dela.
  await riscarNaVista(
    pagina,
    [[d - 100, p + h / 2], [d + l + 100, p + h / 2], [d + l + 100, p + h + 200], [d - 100, p + h + 200], [d - 100, p + h / 2]],
    { tremor: false },
  );
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '43d. "Criar" fecha o painel do móvel na frente da janela');
  await desligarDesenho(pagina);
  // Toca na parte do móvel que está acima da janela (a janela, na vista, só vai até p + h).
  await tocarNaVista(pagina, d - 50, p + h + 100);
  await esperarPainel(pagina);
  const avisos = await painelDaVista(pagina).locator('ul.painel-lista li').allInnerTexts();
  confere(
    avisos.some((t) => t.includes('na frente de uma janela')),
    `43d. o móvel na frente da janela mostra o aviso "na frente de uma janela" em ul.painel-lista (${avisos.join(' | ') || 'nenhum'})`,
  );
});

await bloco('43d só leitura: com o balcão salvo, a aba só leitura não abre a vista nem painel e mostra o aviso de sempre', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'So-leitura-balcao');
  await balcaoNaSala(pagina);
  await pagina.getByRole('button', { name: 'Salvar', exact: false }).first().click().catch(() => {});
  await pagina.waitForTimeout(500);
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.locator('article.projeto', { has: outra.locator('h3:text-is("So-leitura-balcao")') }).getByRole('button', { name: /^Abrir$/ }).click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  await clicarAba(outra, 'Croqui');
  await ajustar(outra);
  // O toque na parede (o mesmo ponto do bloco 25; o móvel fica nessa parede): a planta devolve o aviso, sem vista nem painel.
  await tocarMm(outra, -900, -1470);
  await outra.waitForTimeout(400);
  confere((await outra.locator('section.vista-parede').count()) === 0, '43d. a vista do móvel não abre numa aba só leitura');
  confere((await outra.locator('section.painel-croqui').count()) === 0, '43d. nenhum painel abre numa aba só leitura');
  confere(((await avisoDaFolha(outra)) ?? '').includes('só leitura'), '43d. o toque mostra o aviso de só leitura');
  await outra.close();
});

// As três telas do 43e (a do iPad deitado, a do iPad em pé e a de 1024 x 768).
const TELAS_43E = [
  { width: 1180, height: 820 },
  { width: 820, height: 1180 },
  { width: 1024, height: 768 },
];

// Cancelar e Confirmar inteiros dentro da janela, e com o próprio botão no centro (nada por cima).
async function conferirRodape43e(pagina, tamanho, rotulo) {
  for (const nome of ['Cancelar', 'Confirmar']) {
    const caixa = await botaoDoPainel(pagina, nome).boundingBox();
    confere(
      caixa !== null && caixa.x >= 0 && caixa.y >= 0 && caixa.x + caixa.width <= tamanho.width && caixa.y + caixa.height <= tamanho.height,
      `43e. ${rotulo}: "${nome}" inteiro dentro da janela (${JSON.stringify(caixa)})`,
    );
    const cobertoPor = await pagina.evaluate((texto) => {
      const b = [...document.querySelectorAll('section.painel-croqui button')].find((e) => e.textContent.trim() === texto);
      if (!b) return 'sem o botão';
      const r = b.getBoundingClientRect();
      const el = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      if (!el) return 'fora da tela';
      return el === b || b.contains(el) ? 'ok' : `coberto por ${el.tagName}.${el.className}`;
    }, nome);
    confere(cobertoPor === 'ok', `43e. ${rotulo}: no centro de "${nome}" está o próprio botão (${cobertoPor})`);
  }
}

// Onde estão o teclado da medida, as teclas "0" e ",", o miolo, o rodapé e a lista de avisos (em px da janela), e a
// rolagem do miolo. Sem painel ou sem teclado, `null`.
async function medidasDoTecladoNoPainel(pagina) {
  return pagina.evaluate(() => {
    const painel = document.querySelector('section.painel-croqui');
    const miolo = painel?.querySelector('.painel-miolo');
    const rodape = painel?.querySelector('.painel-rodape');
    const grupo = painel?.querySelector('[role="group"][aria-label="Teclado da medida"]');
    if (!miolo || !rodape || !grupo) return null;
    const caixa = (el) => {
      const r = el.getBoundingClientRect();
      return { topo: r.top, base: r.bottom, esquerda: r.left, direita: r.right };
    };
    const teclas = {};
    for (const b of grupo.querySelectorAll('button')) {
      const texto = b.textContent.trim();
      if (texto === '0' || texto === ',') teclas[texto] = caixa(b);
    }
    const lista = painel.querySelector('ul.painel-lista');
    return {
      teclas,
      teclado: caixa(grupo),
      miolo: caixa(miolo),
      rodape: caixa(rodape),
      lista: lista ? caixa(lista) : null,
      rolagem: miolo.scrollTop,
      janela: { largura: innerWidth, altura: innerHeight },
    };
  });
}

// As teclas "0" e "," inteiras, dentro do miolo e acima do rodapé, sem rolagem; e a lista de avisos (se há) depois do
// teclado. `medidas` é o de `medidasDoTecladoNoPainel`.
function conferirTeclas43e(medidas, rotulo, { rolando = false } = {}) {
  if (medidas === null) {
    confere(false, `43e. ${rotulo}: sem o painel ou o teclado da medida`);
    return;
  }
  for (const tecla of ['0', ',']) {
    const k = medidas.teclas[tecla];
    const inteira =
      k !== undefined &&
      k.esquerda >= 0 &&
      k.direita <= medidas.janela.largura &&
      k.topo >= medidas.miolo.topo &&
      k.base <= medidas.miolo.base &&
      k.base <= medidas.rodape.topo &&
      k.base <= medidas.janela.altura;
    confere(
      inteira,
      `43e. ${rotulo}: a tecla "${tecla}" inteira e acima do rodapé (tecla ${JSON.stringify(k)}; miolo ${JSON.stringify(medidas.miolo)}; rodapé a partir de ${medidas.rodape.topo})`,
    );
  }
  if (!rolando) confere(medidas.rolagem === 0, `43e. ${rotulo}: o miolo sem rolar (scrollTop ${medidas.rolagem})`);
  if (medidas.lista !== null) {
    confere(
      medidas.lista.topo >= medidas.teclado.base - 1,
      `43e. ${rotulo}: a lista de avisos fica depois do teclado (lista a partir de ${medidas.lista.topo}; teclado até ${medidas.teclado.base})`,
    );
  }
}

// 1024 x 768 com o aéreo (decisão do contrato J3): com seis campos e um aviso, o miolo rola. Antes de rolar, o
// rodapé está inteiro à vista e o "0" aparece inteiro, acima do rodapé.
// Depois de rolar o miolo até o fim, o "0" e a vírgula ficam inteiros acima do rodapé.
async function conferirRolagem43e(pagina, rotulo) {
  const antes = await medidasDoTecladoNoPainel(pagina);
  if (antes === null) {
    confere(false, `43e. ${rotulo}: sem o painel ou o teclado da medida`);
    return;
  }
  const zero = antes.teclas['0'];
  confere(
    antes.rodape.topo >= 0 && antes.rodape.base <= antes.janela.altura,
    `43e. ${rotulo}: o rodapé está inteiro à vista (rodapé ${JSON.stringify(antes.rodape)}; janela ${antes.janela.altura} px)`,
  );
  confere(
    zero !== undefined && zero.topo >= antes.miolo.topo && zero.base <= antes.miolo.base && zero.base <= antes.rodape.topo,
    `43e. ${rotulo}: o "0" inteiro no miolo e acima do rodapé, antes de rolar (tecla ${JSON.stringify(zero)}; miolo ${JSON.stringify(antes.miolo)})`,
  );
  confere(antes.rolagem === 0, `43e. ${rotulo}: antes de rolar, o miolo está no topo (scrollTop ${antes.rolagem})`);
  await pagina.evaluate(() => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    miolo.scrollTop = miolo.scrollHeight;
  });
  await pagina.waitForTimeout(300);
  const depois = await medidasDoTecladoNoPainel(pagina);
  confere(depois !== null && depois.rolagem > 0, `43e. ${rotulo}: o miolo rola até o fim (scrollTop ${depois?.rolagem})`);
  conferirTeclas43e(depois, rotulo, { rolando: true });
}

await bloco('43e layout: com o campo ativo e o teclado, Cancelar e Confirmar inteiros e sem nada por cima, em três telas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout painel movel');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_ACIMA_DO_PE, { tremor: false });
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  await painelSumiu(pagina);
  await desligarDesenho(pagina);
  await tocarNaVista(pagina, 900, 2300);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await pagina.waitForTimeout(300);
  confere(await temTeclado(pagina), '43e. com o campo ativo, o teclado aparece');
  const avisos = await painelDaVista(pagina).locator('ul.painel-lista li').allInnerTexts();
  confere(
    avisos.some((t) => t.includes('do pé-direito')),
    `43e. a lista de avisos traz o do pé-direito (${avisos.join(' | ') || 'nenhum'})`,
  );
  for (const tamanho of TELAS_43E) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await conferirRodape43e(pagina, tamanho, rotulo);
    if (tamanho.width === 1024) await conferirRolagem43e(pagina, rotulo);
    else conferirTeclas43e(await medidasDoTecladoNoPainel(pagina), rotulo);
    if (tamanho.width === 1180) await capturar(pagina, 'parede-43-movel-1180.png');
    if (tamanho.width === 820) await capturar(pagina, 'parede-43-movel-820.png');
  }

  // O balcão (sem "Do piso"): largura, altura e profundidade numa linha só, da mesma altura; o teclado inteiro.
  const balcao = await paginaNova(contexto, erros);
  await novoProjeto(balcao, 'Layout balcao');
  await balcaoNaSala(balcao);
  await tocarNoBalcao(balcao);
  await campoDoPainel(balcao, 'Largura').click();
  await balcao.waitForTimeout(300);
  confere(await temTeclado(balcao), '43e. balcão: com o campo ativo, o teclado aparece');
  for (const tamanho of TELAS_43E) {
    const rotulo = `balcão ${tamanho.width} x ${tamanho.height}`;
    await balcao.setViewportSize(tamanho);
    await balcao.waitForTimeout(400);
    const caixas = await Promise.all(['Largura', 'Altura', 'Profundidade'].map((nome) => campoDoPainel(balcao, nome).boundingBox()));
    const [a, b, c] = caixas;
    confere(
      caixas.every((x) => x !== null) &&
        Math.abs(a.y - b.y) <= 1 &&
        Math.abs(a.y - c.y) <= 1 &&
        Math.abs(a.height - b.height) <= 1 &&
        Math.abs(a.height - c.height) <= 1,
      `43e. ${rotulo}: largura, altura e profundidade na mesma linha e da mesma altura (${JSON.stringify(caixas)})`,
    );
    await conferirRodape43e(balcao, tamanho, rotulo);
    conferirTeclas43e(await medidasDoTecladoNoPainel(balcao), rotulo);
    if (tamanho.width === 1180) await capturar(balcao, 'parede-43-balcao-1180.png');
  }
});

await bloco('43e erro à vista com o teclado: Cancelar, Confirmar e a frase do erro inteiros em 1180 x 820', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout erro balcao');
  await balcaoNaSala(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '5000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const tamanho = { width: 1180, height: 820 };
  await pagina.setViewportSize(tamanho);
  await pagina.waitForTimeout(400);
  const erro = await erroDoPainel(pagina);
  confere(erro.length > 0, `43e. o erro da largura 5000 aparece no painel (${erro})`);
  confere(await temTeclado(pagina), '43e. com o erro, o teclado da medida segue na tela');
  const caixaDoErro = await painelDaVista(pagina).locator('.painel-erro').boundingBox();
  confere(
    caixaDoErro !== null &&
      caixaDoErro.x >= 0 &&
      caixaDoErro.y >= 0 &&
      caixaDoErro.x + caixaDoErro.width <= tamanho.width &&
      caixaDoErro.y + caixaDoErro.height <= tamanho.height,
    `43e. a frase do erro inteira à vista (${JSON.stringify(caixaDoErro)})`,
  );
  await conferirRodape43e(pagina, tamanho, 'balcão com erro 1180 x 820');
  conferirTeclas43e(await medidasDoTecladoNoPainel(pagina), 'balcão com erro 1180 x 820');
  const medidas = await medidasDoTecladoNoPainel(pagina);
  console.log(`  43e (informe): balcão com erro 1180 x 820, teclas 0 e vírgula ${JSON.stringify(medidas?.teclas)}, miolo ${JSON.stringify(medidas?.miolo)}`);
});

await bloco('43f caneta com o painel do balcão aberto: toque curto sem tinta; risco reto dentro dele põe a divisória', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Caneta com painel');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  confere(await desenhoLigado(pagina), '43f. o desenho segue ligado depois de criar o balcão');
  // O toque curto da caneta no balcão: abre o painel e não deixa tinta.
  await tocarNaVista(pagina, 900, 400, 'pen');
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `43f. o toque curto da caneta no balcão abre o painel "Balcão" (${await tituloDoPainel(pagina)})`);
  confere((await tintasComPontos(pagina)) === 0, '43f. o toque da caneta não deixa tinta (polyline.tinta sem pontos)');
  // Risco reto dentro do balcão com o painel dele aberto e nada digitado: põe a divisória; o painel fecha e a faixa diz a medida.
  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false });
  await esperarPecas(pagina, 1);
  confere((await painelDaVista(pagina).count()) === 0, '43f. o risco reto fecha o painel do balcão');
  const faixa = (await textoDaFaixa(pagina)).trim();
  confere(RE_DIVISORIA.test(faixa), `43f. a faixa diz a medida da divisória (${faixa})`);
  confere((await contarPecas(pagina)) === 1, `43f. a divisória está à vista (${await contarPecas(pagina)} peças)`);
});

await bloco('43f com 900 digitado no painel do balcão, o risco reto é recusado: o 900 fica e o projeto não muda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Caneta recusa');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  // O "antes" sai antes de abrir o painel: exportar vai à Planta e volta, e isso fecha o painel e pode desligar o desenho.
  const antes = await exportarProjeto(pagina);
  if (!(await desenhoLigado(pagina))) await ligarDesenho(pagina);
  await tocarNaVista(pagina, 600, 400, 'pen');
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false });
  await pagina.waitForTimeout(400);
  confere((await painelDaVista(pagina).count()) === 1, '43f. o risco reto com 900 digitado não fecha o painel');
  confere((await numeroDoCampo(pagina, 'Largura')) === 900, `43f. o 900 continua no campo Largura (${await valorDoCampo(pagina, 'Largura')})`);
  confere(
    (await painelDaVista(pagina).innerText()).includes('Confirme ou cancele a medida primeiro.'),
    '43f. o recado "Confirme ou cancele a medida primeiro." aparece dentro do painel',
  );
  confere((await contarPecas(pagina)) === 0, '43f. nenhuma divisória é posta');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '43f. depois de "Cancelar", o projeto é o de antes do risco recusado');
});

// --- Bloco 43g (contrato L2): móvel dentro de um vão, o toque vai ao móvel; o vão fora dele é o do vão ---
await bloco('43g móvel dentro de um vão: o toque no nicho abre o painel do nicho; o toque no vão fora dele abre o do vão', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Nicho no vao');
  await salaComAbertura(pagina, 'Vão', 0);
  // O vão (900 x 2100 por padrão): distância, largura, peitoril e altura, lidas das cotas (como no 43d da janela).
  const d = (await cotasDe(pagina, 'trecho'))[0].valor;
  const l = (await cotasDe(pagina, 'abertura-largura'))[0].valor;
  const p = (await cotasDe(pagina, 'abertura-peitoril'))[0]?.valor ?? 0;
  const h = (await cotasDe(pagina, 'abertura-altura'))[0].valor;
  await ligarDesenho(pagina);
  // O nicho inteiro dentro do vão: de 30% a 70% da largura e da altura dele.
  const nicho = [
    [d + 0.3 * l, p + 0.3 * h],
    [d + 0.7 * l, p + 0.3 * h],
    [d + 0.7 * l, p + 0.7 * h],
    [d + 0.3 * l, p + 0.7 * h],
    [d + 0.3 * l, p + 0.3 * h],
  ];
  await riscarNaVista(pagina, nicho, { tremor: false });
  await esperarPainel(pagina);
  if (!(await escolhaMarcada(pagina, 'Nicho'))) {
    await painelDaVista(pagina).getByRole('button', { name: 'Nicho', exact: true }).click();
  }
  confere(await escolhaMarcada(pagina, 'Nicho'), '43g. o nicho fica marcado (ou o tipo é trocado no painel)');
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '43g. "Criar" fecha o painel do nicho');
  await desligarDesenho(pagina);

  // O meio do nicho: o painel é o dele, e não o do vão.
  await tocarNaVista(pagina, d + 0.5 * l, p + 0.5 * h);
  await esperarPainel(pagina);
  const titulo = await tituloDoPainel(pagina);
  confere(titulo === 'Nicho', `43g. tocar no nicho, dentro do vão, abre o painel "Nicho" (${titulo})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // Embaixo do vão, longe do nicho: o painel do vão.
  await tocarNaVista(pagina, d + 0.5 * l, p + 0.05 * h);
  await esperarPainel(pagina);
  const tituloDoVao = await tituloDoPainel(pagina);
  confere(tituloDoVao.includes('Vão'), `43g. tocar no vão fora do nicho abre o painel "Vão" (${tituloDoVao})`);
});

// --- Bloco 44 (contrato J3): "Desfazer", "Salvar" e a frase com o "Móvel novo" aberto ---
// O "Desfazer" da barra da vista (pelo começo do nome, para pegar "Desfazer móvel novo"), e o "Refazer" com o estado.
const desfazerDaVista = (pagina) => botaoDaVista(pagina, /^Desfazer/);
const estadoDoRefazerDaVista = (pagina) =>
  pagina.$$eval('section.vista-parede button, header.barra-celular button:not(.nome-do-projeto)', (els) =>
    els
      .filter((b) => /^Refazer/.test(b.getAttribute('aria-label') ?? ''))
      .map((b) => ({ texto: b.textContent.trim(), desabilitado: b.disabled, rotulo: b.getAttribute('aria-label') })),
  );
// "Salvar" com o "Móvel novo" aberto: "Salvar alterações" se há mudança pendente, senão "Salvar". Espera a vista voltar.
async function salvarComPrevia(pagina) {
  const nome = (await botaoSalvarDaVista(pagina, 'Salvar alterações').count()) === 1 ? 'Salvar alterações' : 'Salvar';
  await botaoSalvarDaVista(pagina, nome).click();
  await pagina.waitForTimeout(500);
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
}

await bloco('44 "Desfazer" com o "Móvel novo" aberto tira só a prévia; o segundo "Desfazer" tira o balcão', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Desfazer previa');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  confere(await desenhoLigado(pagina), '44. o desenho segue ligado depois de criar o balcão');
  // Um contorno novo abre o "Móvel novo": o "Desfazer" é o da prévia.
  await riscarNaVista(pagina, CONTORNO_DIREITA, { tremor: false });
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '44. o contorno novo abre o "Móvel novo"');
  const naPrevia = await estadoDoDesfazerDaVista(pagina);
  confere(
    naPrevia.length === 1 && naPrevia[0].rotulo === 'Desfazer móvel novo' && !naPrevia[0].desabilitado,
    `44. com o "Móvel novo" aberto, o "Desfazer" diz "Desfazer móvel novo" e está habilitado (${JSON.stringify(naPrevia)})`,
  );
  const refazerAntes = await estadoDoRefazerDaVista(pagina);
  // 1º toque: painel e prévia somem; o "Móvel" segue ligado; o "Refazer" fica como estava. Não se exporta antes disto,
  // porque exportar vai à Planta, refaz a vista e desliga o desenho.
  await desfazerDaVista(pagina).click();
  confere(await painelSumiu(pagina), '44. o 1º "Desfazer" fecha o "Móvel novo"');
  confere((await previaDoMovel(pagina)) === null, '44. o 1º "Desfazer" tira a prévia da tela');
  confere(await desenhoLigado(pagina), '44. o 1º "Desfazer" deixa o "Móvel" ligado (aria-pressed true)');
  confere(
    JSON.stringify(await estadoDoRefazerDaVista(pagina)) === JSON.stringify(refazerAntes),
    `44. o "Refazer" fica como estava (${JSON.stringify(refazerAntes)})`,
  );
  const semPrevia = await estadoDoDesfazerDaVista(pagina);
  confere(
    semPrevia.length === 1 && semPrevia[0].rotulo !== 'Desfazer móvel novo',
    `44. sem a prévia, o "Desfazer" não diz "Desfazer móvel novo" (${JSON.stringify(semPrevia)})`,
  );
  // Um contorno novo com a caneta ainda abre o "Móvel novo" (o desenho seguiu ligado). "Cancelar" não grava.
  await riscarNaVista(pagina, CONTORNO_DIREITA, { tremor: false });
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '44. com o desenho ligado, um contorno novo com a caneta abre o "Móvel novo"');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '44. "Cancelar" fecha o "Móvel novo"');
  const meio = await exportarProjeto(pagina);
  confere(moveisDoProjeto(meio).length === 1, `44. depois do 1º "Desfazer", o projeto exportado tem 1 móvel (${moveisDoProjeto(meio).length})`);
  // 2º "Desfazer", sem prévia: o balcão some.
  await pagina.waitForSelector('section.vista-parede', { timeout: 10_000 });
  await desfazerDaVista(pagina).click();
  await pagina.waitForTimeout(300);
  const fim = await exportarProjeto(pagina);
  confere(moveisDoProjeto(fim).length === 0, `44. o 2º "Desfazer" tira o balcão (0 móveis; ${moveisDoProjeto(fim).length})`);
});

// Os bytes do arquivo exportado (o `.axarq` do download), sem ler o JSON: o caso 44b o importa de novo.
async function exportarBytes(pagina) {
  const atual = await abaEscolhida(pagina);
  await clicarAba(pagina, 'Planta');
  const onde = await abrirMaisDoProjeto(pagina);
  const [download] = await Promise.all([
    pagina.waitForEvent('download', { timeout: 30_000 }),
    onde.getByRole('button', { name: 'Exportar', exact: true }).click(),
  ]);
  const caminho = join(PASTA_TEMP, `exp-${Date.now()}-${Math.random().toString(36).slice(2)}.axarq`);
  await download.saveAs(caminho);
  if (atual) await clicarAba(pagina, atual);
  if (atual === 'Planta' || atual === '3D') await fecharMaisDoProjeto(pagina);
  return readFile(caminho);
}

await bloco('44b "Desfazer" com a prévia e a pilha da vista vazia: habilitado, e depois volta ao que era', async (contexto, erros) => {
  // A pilha da vista só começa vazia num projeto aberto de arquivo: a sala feita aqui, exportada e importada de novo.
  // (Na mesma sessão, o "Desfazer" da vista desfaz o último passo da planta, o "Desenhar cômodo".)
  const origem = await paginaNova(contexto, erros);
  await novoProjeto(origem, 'sala-vazia');
  await abrirSalaDeBaixo(origem);
  const bytes = await exportarBytes(origem);
  await origem.close();
  // Em outro contexto (outro armazenamento): o projeto de origem não fica na lista da importação.
  const outro = await novoContexto(navegador);
  const pagina = await paginaNova(outro, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('sala-vazia.axarq', bytes)]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina
    .locator('article.projeto', { has: pagina.locator('h3:text-is("sala-vazia")') })
    .getByRole('button', { name: /^Abrir/ })
    .click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  // Sala sem medida travada e sem móvel: a pilha da vista tem de estar vazia, com o "Desfazer" apagado.
  const antes = await estadoDoDesfazerDaVista(pagina);
  confere(
    antes.length === 1 && antes[0].desabilitado,
    `44b. com a pilha vazia, o "Desfazer" está apagado antes do desenho (${JSON.stringify(antes)})`,
  );
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '44b. o contorno abre o "Móvel novo"');
  const naPrevia = await estadoDoDesfazerDaVista(pagina);
  confere(
    naPrevia.length === 1 && naPrevia[0].rotulo === 'Desfazer móvel novo' && !naPrevia[0].desabilitado,
    `44b. com a pilha vazia e a prévia, o "Desfazer" está habilitado e diz "Desfazer móvel novo" (${JSON.stringify(naPrevia)})`,
  );
  await desfazerDaVista(pagina).click();
  confere(await painelSumiu(pagina), '44b. o "Desfazer" fecha o "Móvel novo"');
  const depois = await estadoDoDesfazerDaVista(pagina);
  confere(
    JSON.stringify(depois) === JSON.stringify(antes),
    `44b. depois da prévia, o "Desfazer" volta a ser o de antes (${JSON.stringify(depois)})`,
  );
  await outro.close();
});

await bloco('44c "Salvar" com a prévia: o "Móvel novo" fica com o mesmo tipo, medidas e lado; "Criar" cria um móvel', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Salvar com previa');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  confere(await escolhaMarcada(pagina, 'Balcão'), '44c. o contorno põe "Balcão" marcado (o palpite)');
  // Troca para o Aéreo, outro tipo que não o palpite: a prévia muda de lugar, e é ela que o salvar tem de manter.
  await painelDaVista(pagina).getByRole('button', { name: 'Aéreo', exact: true }).click();
  await esperarEscolha(pagina, 'Aéreo');
  confere(await escolhaMarcada(pagina, 'Aéreo'), '44c. "Aéreo" marcado depois da troca');
  const previaAntes = await previaDoMovel(pagina);
  const painelAntes = await painelDaVista(pagina).boundingBox();
  const fraseAntes = (await fraseDoPainel(pagina)).trim();
  confere(
    (await botaoSalvarDaVista(pagina, 'Salvar alterações').count()) === 1,
    '44c. com o tipo trocado, a barra diz "Salvar alterações"',
  );
  // Dois salvares seguidos antes de criar: o primeiro com "Salvar alterações", o segundo com "Salvar".
  for (const vez of [1, 2]) {
    await salvarComPrevia(pagina);
    const quando = `${vez}º salvar`;
    confere(
      (await painelDaVista(pagina).count()) === 1 && (await tituloDoPainel(pagina)).includes('Móvel novo'),
      `44c. ${quando}: o "Móvel novo" continua aberto`,
    );
    confere(
      (await escolhaMarcada(pagina, 'Aéreo')) && !(await escolhaMarcada(pagina, 'Balcão')),
      `44c. ${quando}: o "Aéreo" segue marcado, e não o palpite "Balcão"`,
    );
    confere((await fraseDoPainel(pagina)).trim() === fraseAntes, `44c. ${quando}: as medidas são as mesmas ("${fraseAntes}")`);
    const painelDepois = await painelDaVista(pagina).boundingBox();
    confere(
      Boolean(painelAntes && painelDepois) &&
        Math.abs(painelDepois.x - painelAntes.x) <= 1 &&
        Math.abs(painelDepois.y - painelAntes.y) <= 1,
      `44c. ${quando}: o painel segue do mesmo lado da tela (${JSON.stringify(painelAntes)} e ${JSON.stringify(painelDepois)})`,
    );
    const previaDepois = await previaDoMovel(pagina);
    confere(
      Boolean(previaAntes && previaDepois) && !previaMudou(previaAntes, previaDepois),
      `44c. ${quando}: a prévia continua desenhada, no mesmo lugar (${JSON.stringify(previaAntes?.caixa)} e ${JSON.stringify(previaDepois?.caixa)})`,
    );
    confere(await desenhoLigado(pagina), `44c. ${quando}: o "Móvel" segue ligado`);
    confere((await botaoSalvarDaVista(pagina, 'Salvar').count()) === 1, `44c. ${quando}: a barra diz "Salvar"`);
  }
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '44c. "Criar" fecha o painel');
  await esperarTexto(pagina, 'Aéreo criado.', 10_000).catch(() => {});
  confere((await textoDaFaixa(pagina)).includes('Aéreo criado.'), '44c. "Criar" põe um Aéreo: a faixa diz "Aéreo criado."');
  const projeto = await exportarProjeto(pagina);
  confere(moveisDoProjeto(projeto).length === 1, `44c. "Criar" cria UM móvel (${moveisDoProjeto(projeto).length})`);
});

await bloco('44d (i) prévia velha não volta: salvar, "Cancelar", "Voltar para a planta" e abrir a parede de novo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Previa velha i');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await salvarComPrevia(pagina);
  confere((await painelDaVista(pagina).count()) === 1, '44d. (i) salvar com a prévia deixa o "Móvel novo" aberto');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '44d. (i) "Cancelar" fecha o painel');
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '44d. (i) abrir a mesma parede de novo: nenhum painel');
  confere(!(await desenhoLigado(pagina)), '44d. (i) abrir a mesma parede de novo: o desenho está desligado');
});

await bloco('44d (ii) prévia velha não volta: salvar e "Voltar para a planta" direto, e abrir a parede de novo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Previa velha ii');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await salvarComPrevia(pagina);
  confere((await painelDaVista(pagina).count()) === 1, '44d. (ii) salvar com a prévia deixa o "Móvel novo" aberto');
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 0, '44d. (ii) abrir a mesma parede de novo: nenhum painel');
});

await bloco('44d (iii) "Salvar" sem prévia com o desenho ligado: o desenho desliga, como antes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Salvar sem previa');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  confere(await desenhoLigado(pagina), '44d. (iii) o desenho está ligado antes de salvar');
  await salvarComPrevia(pagina);
  await esperarDesenhoDesligado(pagina);
  confere(!(await desenhoLigado(pagina)), '44d. (iii) "Salvar" sem prévia: o desenho desliga');
  confere((await painelDaVista(pagina).count()) === 0, '44d. (iii) "Salvar" sem prévia não abre painel');
});

await bloco('44e a frase: só o dedo tocou, "Contorne o lugar"; depois de a caneta tocar, "Contorne com a caneta"; desligar tira', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Frase da caneta');
  await abrirSalaDeBaixo(pagina, { tipo: 'touch' });
  await ligarDesenho(pagina);
  const dedo = (await textoDaFaixa(pagina)).trim();
  confere(
    dedo.includes(CONTORNE) && !dedo.includes(CONTORNE_CANETA),
    `44e. só o dedo tocou: ligar "Móvel" diz "${CONTORNE}" (${dedo})`,
  );
  // Um toque da caneta (sem traço) já conta: depois dele, a frase é a com a caneta.
  await tocarNaVista(pagina, 900, 400, 'pen');
  await desligarDesenho(pagina);
  await ligarDesenho(pagina);
  const caneta = (await textoDaFaixa(pagina)).trim();
  confere(
    caneta.includes(CONTORNE_CANETA) && !caneta.includes(CONTORNE),
    `44e. depois da caneta, desligar e ligar diz "${CONTORNE_CANETA}" (${caneta})`,
  );
  await desligarDesenho(pagina);
  confere(!temPedido(await textoDaFaixa(pagina)), '44e. desligar tira o pedido da faixa');
});

// --- Bloco 44g (contrato L2): a prévia por cima de um balcão existente não se fecha com o toque no corpo dele ---
const CONTORNO_SOBRE_BALCAO = [[1100, 40], [1700, 40], [1700, 870], [1100, 870], [1100, 40]];

await bloco('44g prévia por cima do balcão: o toque do dedo no corpo do balcão não fecha nem troca o "Móvel novo"; Criar cria', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Previa sobre balcao');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  confere(await desenhoLigado(pagina), '44g. o desenho segue ligado depois de criar o balcão');
  // Um contorno que cobre só a parte direita do balcão (500 a 1300 mm): abre o "Móvel novo" por cima dele.
  await riscarNaVista(pagina, CONTORNO_SOBRE_BALCAO, { tremor: false });
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '44g. o contorno por cima do balcão abre o "Móvel novo"');
  confere((await previaDoMovel(pagina)) !== null, '44g. a prévia aparece na vista');
  // O dedo toca o corpo do balcão fora da prévia (a parte esquerda, em 700 mm): nem fecha nem troca o painel.
  await tocarNaVista(pagina, 700, 400, 'touch');
  await pagina.waitForTimeout(400);
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await tituloDoPainel(pagina)).includes('Móvel novo'),
    `44g. o toque do dedo no corpo do balcão não fecha nem troca o "Móvel novo" (${await tituloDoPainel(pagina)})`,
  );
  confere((await previaDoMovel(pagina)) !== null, '44g. a prévia segue desenhada depois do toque no balcão');
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '44g. "Criar" fecha o painel');
  const projeto = await exportarProjeto(pagina);
  confere(
    moveisDoProjeto(projeto).length === 2,
    `44g. "Criar" cria o móvel por cima do balcão (${moveisDoProjeto(projeto).length} móveis; 2 esperados)`,
  );
});

// --- Bloco 44f (contrato L2): o aviso ao abrir a parede, pelo caminho do iPad. Por último: exige o `trunk build`
// refeito depois do `croqui_movel`. ---
const FRASE_FORA_DA_PAREDE = 'está encostado nesta parede, mas girado ou fora dela. Arrume no Axiordos do Windows.';
// O balcão fica na ponta que a correção corta. A planta corta a parede pelo fim (a ponta direita da planta, que na vista é
// a esquerda): com 3100 a 3900 o balcão ficaria dentro dos 2500 mm (medido: ele não sai da parede). Aqui, 100 a 900.
const BALCAO_NA_PONTA_QUE_A_CORRECAO_CORTA = [[100, 40], [900, 40], [900, 870], [100, 870], [100, 40]];

// Corrige a largura da parede de baixo digitando `digitos` no "Corrigir medida" (como `travarLargura`, mas com o número).
async function corrigirLarguraDeBaixo(pagina, digitos) {
  let caixa = null;
  for (const texto of await pagina.locator('g.cotas g.cota text.cota-valor').filter({ hasText: /^(399\d|400\d)$/ }).all()) {
    const b = await texto.boundingBox();
    if (b && (!caixa || b.y > caixa.y)) caixa = b;
  }
  if (!caixa) throw new Error('a cota da parede de baixo (399x ou 400x mm) não está na folha');
  await tocarPx(pagina, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  await digitarNoTeclado(pagina, digitos);
  await pagina.getByRole('button', { name: 'Aplicar', exact: true }).click();
  await pagina.waitForTimeout(400);
  // Com móvel na parede, "Aplicar" pede a confirmação ("1 móvel fica onde está"): "Aplicar assim mesmo" aplica.
  const assimMesmo = pagina.getByRole('button', { name: 'Aplicar assim mesmo', exact: true });
  if ((await assimMesmo.count()) > 0) {
    await assimMesmo.click();
    await pagina.waitForTimeout(400);
  }
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(200);
}

await bloco('44f aviso ao abrir: o balcão fora da parede corrigida mostra a frase, sai em 6 s, não volta com Salvar e some ao voltar à planta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Aviso ao abrir');
  await abrirSalaDeBaixo(pagina);
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, BALCAO_NA_PONTA_QUE_A_CORRECAO_CORTA, { tremor: false });
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  confere(await painelSumiu(pagina), '44f. "Criar" fecha o painel do balcão na ponta que a correção corta');
  await desligarDesenho(pagina);
  const antesDaCorrecao = dadosDoMovel(await exportarProjeto(pagina));
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForTimeout(300);

  // A parede de baixo passa a ter 2500 mm: o balcão (100 a 900 mm, `BALCAO_NA_PONTA_QUE_A_CORRECAO_CORTA`) fica fora dela.
  await corrigirLarguraDeBaixo(pagina, '2500');
  const depoisDaCorrecao = dadosDoMovel(await exportarProjeto(pagina));
  console.log(
    `  44f (informe): balcão antes ${JSON.stringify(antesDaCorrecao.translacao)}, depois da correção ${JSON.stringify(depoisDaCorrecao.translacao)}, largura ${antesDaCorrecao.largura} -> ${depoisDaCorrecao.largura}`,
  );

  // Ao abrir a parede, a faixa diz a frase do balcão que ficou fora dela.
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(300);
  const aoAbrir = await textoDaFaixa(pagina);
  confere(aoAbrir.includes(FRASE_FORA_DA_PAREDE), `44f. ao abrir, a faixa traz a frase do balcão fora da parede (${aoAbrir.trim()})`);

  // A frase sai em 6 s.
  await pagina.waitForTimeout(6_500);
  confere(!(await textoDaFaixa(pagina)).includes(FRASE_FORA_DA_PAREDE), '44f. a frase sai da faixa em 6 s');

  // "Salvar" não a traz de volta.
  await salvarComPrevia(pagina);
  await pagina.waitForTimeout(300);
  confere(!(await textoDaFaixa(pagina)).includes(FRASE_FORA_DA_PAREDE), '44f. "Salvar" não traz a frase de volta');

  // Voltar à planta e abrir a parede de novo; voltar antes dos 6 s: a faixa da planta não traz a frase.
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await pagina.waitForTimeout(200);
  confere((await textoDaFaixa(pagina)).includes(FRASE_FORA_DA_PAREDE), '44f. antes de voltar à planta, a faixa traz a frase (dentro dos 6 s)');
  await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
  await pagina.waitForTimeout(300);
  confere(!(await textoDaFaixa(pagina)).includes(FRASE_FORA_DA_PAREDE), '44f. voltar à planta antes de 6 s: a faixa da planta não traz a frase');

  // A parede vizinha (a da esquerda, por dentro: 45 mm dentro da faixa da parede, como o ponto da de baixo; y -900, longe
  // da cota de comprimento que fica no meio da parede) não tem aviso.
  await abrirVistaEm(pagina, -1989, -900);
  await pagina.waitForTimeout(300);
  confere(!(await textoDaFaixa(pagina)).includes(FRASE_FORA_DA_PAREDE), '44f. a parede vizinha abre sem a frase do balcão');
});

// "Apagar" no painel de um móvel (M3b-2). O balcão, que é simples, some na hora; a faixa diz a frase com o desfazer.
const FRASE_DO_APAGADO = 'Balcão apagado. Desfazer volta atrás.';

// O rodapé do móvel tocado com "Apagar", "Cancelar" e "Confirmar": os três inteiros dentro da janela, numa linha só, e
// nenhum coberto por outra coisa.
async function conferirRodape45d(pagina, tamanho, rotulo) {
  const nomes = ['Apagar', 'Cancelar', 'Confirmar'];
  const caixas = await Promise.all(nomes.map((nome) => botaoDoPainel(pagina, nome).boundingBox()));
  confere(
    caixas.every((c) => c !== null && c.x >= 0 && c.y >= 0 && c.x + c.width <= tamanho.width && c.y + c.height <= tamanho.height),
    `45d. ${rotulo}: os três botões inteiros dentro da janela (${JSON.stringify(caixas)})`,
  );
  confere(
    caixas.every((c) => c !== null && Math.abs(c.y - caixas[0].y) <= 1),
    `45d. ${rotulo}: os três botões numa linha só (y ${caixas.map((c) => (c ? Math.round(c.y) : 'sem caixa')).join(', ')})`,
  );
  for (const nome of nomes) {
    const cobertoPor = await pagina.evaluate((texto) => {
      const b = [...document.querySelectorAll('section.painel-croqui button')].find((e) => e.textContent.trim() === texto);
      if (!b) return 'sem o botão';
      const r = b.getBoundingClientRect();
      const el = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      if (!el) return 'fora da tela';
      return el === b || b.contains(el) ? 'ok' : `coberto por ${el.tagName}.${el.className}`;
    }, nome);
    confere(cobertoPor === 'ok', `45d. ${rotulo}: no centro de "${nome}" está o próprio botão (${cobertoPor})`);
  }
}

await bloco('45 balcão criado: "Apagar" tira o balcão; "Desfazer" o devolve igual; "Refazer" apaga de novo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar balcao');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  confere(dadosDoMovel(antes).quantos === 1, '45. o balcão está no projeto antes de apagar');
  await tocarNoBalcao(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `45. tocar no balcão abre o painel "Balcão" (${await tituloDoPainel(pagina)})`);
  // As formas do desenho da parede antes de apagar (com o balcão nele).
  const formasAntes = await formasDaVista(pagina);
  await botaoDoPainel(pagina, 'Apagar').click();
  confere(await painelSumiu(pagina), '45. "Apagar" fecha o painel');
  const faixa = (await avisoDaFolha(pagina)) ?? '';
  confere(faixa.startsWith(FRASE_DO_APAGADO), `45. a faixa diz "${FRASE_DO_APAGADO}" (${faixa})`);
  confere((await pagina.locator('section.vista-parede g.cotas-do-movel g.cota').count()) === 0, '45. nenhuma cota do balcão na vista');
  confere((await pagina.locator('section.vista-parede g.movel-tocado > *').count()) === 0, '45. nenhum contorno do balcão na vista');
  // O móvel saiu do desenho da parede: as formas da imagem diminuem.
  await pagina.waitForTimeout(300);
  const formasDepois = await formasDaVista(pagina);
  confere(formasAntes > 0 && formasDepois > 0, `45. o desenho da parede não some: formas de ${formasAntes} para ${formasDepois}`);
  confere(formasDepois < formasAntes, `45. "Apagar" tira o balcão do desenho da parede: formas de ${formasAntes} para ${formasDepois}`);
  confere(moveisDoProjeto(await exportarProjeto(pagina)).length === 0, '45. o projeto exportado fica com 0 móveis');

  // "Desfazer" na vista devolve o balcão à vista, e o projeto exportado é o de antes.
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere((await formasDaVista(pagina)) === formasAntes, `45. "Desfazer" devolve as formas do desenho (${await formasDaVista(pagina)}, esperado ${formasAntes})`);
  await tocarNoBalcao(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `45. "Desfazer" devolve o balcão à vista (${await tituloDoPainel(pagina)})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '45. "Desfazer" devolve o projeto exportado igual ao de antes');

  // "Refazer" apaga de novo.
  await botaoDaVista(pagina, /^Refazer/).click();
  await pagina.waitForTimeout(300);
  confere(moveisDoProjeto(await exportarProjeto(pagina)).length === 0, '45. "Refazer" apaga o balcão de novo');
});

await bloco('45b com 900 digitado na largura, "Apagar" apaga; "Desfazer" volta o balcão com 800', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar balcao 900');
  await balcaoNaSala(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  confere(Math.abs((await numeroDoCampo(pagina, 'Largura')) - 900) <= 1, '45b. a largura digitada é 900 no painel');
  await botaoDoPainel(pagina, 'Apagar').click();
  confere(await painelSumiu(pagina), '45b. "Apagar" com 900 digitado fecha o painel');
  confere(moveisDoProjeto(await exportarProjeto(pagina)).length === 0, '45b. o balcão sai com 900 digitado e sem "Confirmar"');
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  const volta = dadosDoMovel(await exportarProjeto(pagina));
  confere(volta.quantos === 1 && Math.abs(volta.largura - 800) <= 1, `45b. "Desfazer" volta o balcão com 800 (${volta.largura})`);
});

await bloco('45c balcão salvo, recarregado e reaberto: o "Desfazer" da planta começa desabilitado; "Apagar" pelo painel tira o balcão; "Desfazer" o devolve com 800', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Apagar salvo');
  await balcaoNaSala(pagina);
  confere(dadosDoMovel(await exportarProjeto(pagina)).quantos === 1, '45c. o balcão está no projeto antes de salvar');
  // Com o apagar ainda não gravado, o botão diz "Salvar alterações" (o nome começa por "Salvar").
  await botaoDaVista(pagina, /^Salvar/).click();
  await pagina.waitForTimeout(500);
  await pagina.reload({ waitUntil: 'load' });
  await esperarLista(pagina);
  await pagina.getByRole('button', { name: 'Abrir', exact: true }).first().click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  confere(dadosDoMovel(await exportarProjeto(pagina)).quantos === 1, '45c. depois de reabrir, o balcão segue no projeto');
  // Ao reabrir, o histórico não vem: o "Desfazer" da planta não está ligado (é o que o programa faz para todo passo).
  // O botão tem de existir (sem ele, a conferência passaria) e estar desabilitado.
  const desfazer = pagina.getByRole('button', { name: 'Desfazer', exact: false }).first();
  const existe = (await desfazer.count()) > 0;
  const ligado = existe && (await desfazer.isEnabled());
  confere(existe && !ligado, '45c. ao reabrir, o "Desfazer" da planta existe e está desabilitado');

  // "Apagar" pelo painel, na vista da parede: o projeto fica com 0 móveis e a faixa diz a frase do apagado.
  await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
  await tocarNoBalcao(pagina);
  await botaoDoPainel(pagina, 'Apagar').click();
  confere(await painelSumiu(pagina), '45c. "Apagar" pelo painel fecha o painel');
  confere(moveisDoProjeto(await exportarProjeto(pagina)).length === 0, '45c. o projeto exportado fica com 0 móveis');
  const faixa = (await avisoDaFolha(pagina)) ?? '';
  confere(faixa.startsWith(FRASE_DO_APAGADO), `45c. a faixa diz "${FRASE_DO_APAGADO}" (${faixa})`);

  // "Desfazer" na vista devolve o balcão com 800.
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  const volta = dadosDoMovel(await exportarProjeto(pagina));
  confere(volta.quantos === 1 && Math.abs(volta.largura - 800) <= 1, `45c. "Desfazer" devolve o balcão com 800 (${volta.largura})`);
});

await bloco('45d rodapé com "Apagar", "Cancelar" e "Confirmar" inteiros e numa linha, em três telas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Rodape apagar');
  await balcaoNaSala(pagina);
  await tocarNoBalcao(pagina);
  for (const tamanho of TELAS_43E) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await conferirRodape45d(pagina, tamanho, rotulo);
    if (tamanho.width === 820) await capturar(pagina, 'parede-45-apagar-820.png');
  }
});


// 45e: o balcão em L do arquivo `testes/dados/parede-do-windows.axarq` (gerado por `croqui_movel/tests/fixture_web.rs`).
// Na parede de baixo ele não é simples: "Apagar" põe a pergunta. Na vista, o L tem a distância 500 e a largura 1500 (x),
// a altura 820 (z); o toque vai no meio dele. Na de cima há um balcão simples com uma divisória que não cabe.
const PAREDE_DO_WINDOWS = join(AQUI, 'dados', 'parede-do-windows.axarq');
const PERGUNTA_DE_APAGAR = 'Este móvel tem partes feitas no Axiordos do Windows. Apagar mesmo assim?';
const TOQUE_NO_L = [1250, 410];
// O L é o móvel de posição (3500, 560) no projeto do arquivo (ver `balcao_em_l` em `tests/comum/mod.rs`).
const ehOL = (m) => m.posicao?.translacao?.[0] === 3500 && m.posicao?.translacao?.[1] === 560;

// Abre o painel do L: toca nele na vista da parede de baixo.
async function abrirPainelDoL(pagina) {
  await tocarNaVista(pagina, ...TOQUE_NO_L);
  await esperarPainel(pagina);
}

// Exportar troca para a Planta e fecha o painel (a vista pode sair junto): volta à vista, se ela saiu, e abre o L.
async function voltarAoPainelDoL(pagina) {
  if ((await pagina.locator('section.vista-parede').count()) === 0) await abrirVistaEm(pagina, 2000, -45);
  await abrirPainelDoL(pagina);
}

const estaNaPergunta = async (pagina) => (await textoDoPainel(pagina)).includes(PERGUNTA_DE_APAGAR);

await bloco('45e balcão em L (não simples): "Apagar" põe a pergunta; "5", Enter e Esc não tiram nada; "Voltar" volta; a segunda "Apagar" tira o L; "Desfazer" devolve o projeto igual', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('parede-do-windows.axarq', await readFile(PAREDE_DO_WINDOWS))]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto').first().getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);

  const antes = await exportarProjeto(pagina);
  const moveisAntes = moveisDoProjeto(antes);
  confere(moveisAntes.length === 3, `45e. o arquivo tem os 3 móveis (balcão em L e os dois balcões de cima): ${moveisAntes.length}`);
  confere(moveisAntes.some(ehOL), '45e. o balcão em L está no arquivo');

  await abrirVistaEm(pagina, 2000, -45);
  await abrirPainelDoL(pagina);
  confere(!(await temTeclado(pagina)), '45e. tocar no L não abre o teclado');

  // "Apagar" põe a pergunta: sem campo, sem teclado, com "Voltar".
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), `45e. "Apagar" no L põe a pergunta (${(await textoDoPainel(pagina)).slice(0, 120)})`);
  confere((await painelDaVista(pagina).locator('button.campo-medida').count()) === 0, '45e. com a pergunta, não há campo de medida');
  confere(!(await temTeclado(pagina)), '45e. com a pergunta, não há teclado');
  confere((await botaoDoPainel(pagina, 'Voltar').count()) === 1, '45e. com a pergunta, há "Voltar"');

  // "5" e Enter não mudam nada. O foco sai do botão antes: com o foco no "Apagar" da pergunta, o Enter o aciona.
  await pagina.evaluate(() => document.activeElement?.blur?.());
  await pagina.keyboard.press('5');
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45e. "5" e Enter não tiram a pergunta');
  // Conferir o projeto exporta, e exportar fecha o painel: por isso a conferência vem depois da pergunta.
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '45e. "5" e Enter não mudam o projeto');
  await voltarAoPainelDoL(pagina);

  // Esc sai da pergunta e volta ao painel do L.
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45e. de novo "Apagar" põe a pergunta');
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  confere(!(await estaNaPergunta(pagina)), '45e. Esc tira a pergunta');
  confere((await painelDaVista(pagina).count()) === 1 && (await botaoDoPainel(pagina, 'Apagar').count()) === 1, '45e. Esc volta ao painel do L');

  // "Voltar" também sai da pergunta e deixa o painel do L aberto.
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(300);
  confere(!(await estaNaPergunta(pagina)), '45e. "Voltar" tira a pergunta');
  confere((await painelDaVista(pagina).count()) === 1, '45e. "Voltar" deixa o painel do L aberto');

  // Dois cliques seguidos no mesmo ponto do "Apagar" do rodapé normal (sem espera): o segundo cai no "Voltar" da
  // pergunta, e o L fica no projeto. Nas três telas, porque o rodapé muda de lugar com o tamanho.
  for (const tamanho of TELAS_43E) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await voltarAoPainelDoL(pagina);
    const caixa = await botaoDoPainel(pagina, 'Apagar').boundingBox();
    confere(
      caixa !== null && caixa.x >= 0 && caixa.y >= 0 && caixa.x + caixa.width <= tamanho.width && caixa.y + caixa.height <= tamanho.height,
      `45e. ${rotulo}: o "Apagar" do rodapé está inteiro na tela (${JSON.stringify(caixa)})`,
    );
    const x = caixa.x + caixa.width / 2;
    const y = caixa.y + caixa.height / 2;
    await pagina.mouse.click(x, y);
    await pagina.mouse.click(x, y);
    await pagina.waitForTimeout(300);
    const projetoDepois = await exportarProjeto(pagina);
    confere(moveisDoProjeto(projetoDepois).some(ehOL), `45e. ${rotulo}: dois cliques seguidos no "Apagar" não tiram o L do projeto`);
  }
  // Exportar fecha o painel: ele volta ao L para o resto do bloco.
  await voltarAoPainelDoL(pagina);

  // A captura: a pergunta na tela no iPad em pé (820 x 1180).
  await pagina.setViewportSize({ width: 820, height: 1180 });
  await pagina.waitForTimeout(400);
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45e. a pergunta está na tela para a captura (820 x 1180)');
  await capturar(pagina, 'parede-45-pergunta-820.png');

  // A segunda "Apagar" tira o L: a faixa diz a frase do apagado, e no projeto sobra só o balcão de cima, igual.
  await botaoDoPainel(pagina, 'Apagar').click();
  confere(await painelSumiu(pagina), '45e. a segunda "Apagar" fecha o painel');
  const faixa = (await avisoDaFolha(pagina)) ?? '';
  confere(faixa.startsWith(FRASE_DO_APAGADO), `45e. a faixa diz "${FRASE_DO_APAGADO}" (${faixa})`);
  const projetoDepois = await exportarProjeto(pagina);
  const depois = moveisDoProjeto(projetoDepois);
  confere(!depois.some(ehOL), '45e. no projeto exportado não há mais o balcão em L');
  confere(depois.length === 2, `45e. sobram os 2 outros móveis (${depois.length} de ${moveisAntes.length})`);
  // Por id (a chave do mapa `moveis`): os mesmos dois de antes, e cada um igual ao do arquivo.
  const idsSemL = Object.keys(antes.moveis).filter((id) => !ehOL(antes.moveis[id])).sort();
  confere(isDeepStrictEqual(Object.keys(projetoDepois.moveis).sort(), idsSemL), '45e. sobram os mesmos ids dos dois móveis do arquivo');
  confere(
    idsSemL.every((id) => isDeepStrictEqual(projetoDepois.moveis[id], antes.moveis[id])),
    '45e. cada um dos dois móveis que sobram sai igual ao do arquivo',
  );

  // "Desfazer" na vista devolve o projeto igual ao do arquivo.
  if ((await pagina.locator('section.vista-parede').count()) === 0) await abrirVistaEm(pagina, 2000, -45);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '45e. "Desfazer" devolve o projeto igual ao do arquivo');
});

// 45f (M3b-2, contrato Q3d): a parede de cima do mesmo arquivo, com dois balcões simples: A (distância 500, largura 500)
// e B (distância 1400, largura 600, com bancada e 1 prateleira regulável). A bancada conta como parte feita no Windows:
// "Apagar" no B põe a pergunta. O toque na planta cai 45 mm para dentro da faixa da parede de cima (longe da cota do
// meio); na vista, os centros de A e de B em mm (distância da esquerda, altura).
const PAREDE_DE_CIMA = [3300, 3045];
const TOQUE_NO_A = [900, 435];
const TOQUE_NO_B = [1700, 435];
const ehOA = (m) => m.posicao?.translacao?.[0] === 500 && m.posicao?.translacao?.[1] === 2440;
const ehOB = (m) => m.posicao?.translacao?.[0] === 1400 && m.posicao?.translacao?.[1] === 2440;
const RISCO_EM_PE_NO_B = [[1700, 100], [1700, 800]];

// Abre o arquivo do Windows e a planta dele (como no 45e).
async function abrirParedeDoWindows(contexto, erros) {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('parede-do-windows.axarq', await readFile(PAREDE_DO_WINDOWS))]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina.locator('article.projeto').first().getByRole('button', { name: /^Abrir/ }).click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha', { timeout: 30_000 });
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  return pagina;
}

// Abre a vista de uma parede pela planta. Antes, um toque no meio da sala (vazio) tira a seleção de parede que possa
// ter ficado marcada.
async function abrirVistaDaPlanta(pagina, x, y) {
  await tocarMm(pagina, 2000, 1500);
  await pagina.waitForTimeout(300);
  await abrirVistaEm(pagina, x, y);
}

// Abre a vista da parede de cima se ela saiu (exportar pode fechá-la) e toca no ponto dado; espera o painel.
async function tocarNaParedeDeCima(pagina, [x, z]) {
  if ((await pagina.locator('section.vista-parede').count()) === 0) await abrirVistaDaPlanta(pagina, ...PAREDE_DE_CIMA);
  await tocarNaVista(pagina, x, z);
  await esperarPainel(pagina);
}

// A caixa do primeiro elemento que casa, ou null (sem esperar: `count` antes de `boundingBox`).
async function caixaDe(locator) {
  return (await locator.count()) > 0 ? locator.first().boundingBox() : null;
}

await bloco('45f balcão com bancada (B) na parede de cima: "Apagar" põe a pergunta; o toque em B fica; o toque em A põe o recado acima da frase; "Voltar" mantém 100; "Cancelar" não grava; dois cliques perto da borda não tiram B; "Apagar" duas vezes tira B; "Desfazer" devolve', async (contexto, erros) => {
  const pagina = await abrirParedeDoWindows(contexto, erros);
  const antes = await exportarProjeto(pagina);
  confere(moveisDoProjeto(antes).length === 3, `45f. o arquivo tem 3 móveis: ${moveisDoProjeto(antes).length}`);
  confere(moveisDoProjeto(antes).some(ehOB), '45f. o balcão B está no arquivo');

  // Antes de tudo (contrato Q3d, passo 6b): com o desenho ligado, um risco reto em pé no meio do B põe uma divisória nele.
  // Desligado o desenho, "Apagar" no B põe a pergunta, e tocar na divisória dele a mantém; "Voltar", e "Desfazer" tira o risco.
  await abrirVistaDaPlanta(pagina, ...PAREDE_DE_CIMA);
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, RISCO_EM_PE_NO_B, { tremor: false });
  await esperarPecas(pagina, 1);
  confere((await contarPecas(pagina)) === 1, `45f. 6b. o risco no meio do B põe 1 divisória (${await contarPecas(pagina)})`);
  await desligarDesenho(pagina);
  // Passo 5 (contrato Q3e): antes do "Apagar", o mesmo ponto do corpo de B (`TOQUE_NO_B`), que cai sobre a divisória,
  // abre "Divisória". Fecha o painel e abre o B de novo, pelo corpo.
  await tocarNaVista(pagina, ...TOQUE_NO_B);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Divisória', `45f. 5. o ponto de B sobre a divisória abre "Divisória" (${await tituloDoPainel(pagina)})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '45f. 5. "Cancelar" fecha o painel da divisória');
  await tocarNaVista(pagina, 1500, 435);
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45f. 6b. "Apagar" no B, com a divisória dele, põe a pergunta');
  await tocarNaVista(pagina, ...TOQUE_NO_B);
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45f. 6b. tocar na divisória do B mantém a pergunta');
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(300);
  await botaoDaVista(pagina, 'Desfazer').click();
  await esperarPecas(pagina, 0);
  confere((await contarPecas(pagina)) === 0, '45f. 6b. "Desfazer" tira o risco da divisória do B');

  // Os passos do contrato começam com a vista da parede de cima aberta (o acréscimo 6b a deixou aberta).
  await tocarNaVista(pagina, ...TOQUE_NO_B);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `45f. tocar em B abre o painel "Balcão" (${await tituloDoPainel(pagina)})`);
  confere(Math.abs((await numeroDoCampo(pagina, 'Do canto esquerdo')) - 1400) <= 1, '45f. o painel é o de B (canto esquerdo 1400)');

  // a. 100 em "Do canto esquerdo"; "Apagar" põe a pergunta.
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '100');
  confere(Math.abs((await numeroDoCampo(pagina, 'Do canto esquerdo')) - 100) <= 1, '45f. a. o canto esquerdo digitado é 100');
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), `45f. a. "Apagar" em B põe a pergunta (${(await textoDoPainel(pagina)).slice(0, 120)})`);

  // b. o toque no corpo do próprio B: a pergunta fica.
  await tocarNaVista(pagina, ...TOQUE_NO_B);
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45f. b. tocar no corpo de B mantém a pergunta');

  // c. o toque no corpo de A: a pergunta fica, e o recado "Confirme ou cancele a medida primeiro." fica ACIMA da frase.
  await tocarNaVista(pagina, ...TOQUE_NO_A);
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45f. c. tocar em A mantém a pergunta');
  const caixaRecado = await caixaDe(painelDaVista(pagina).locator('p', { hasText: MSG_CONFIRME_PRIMEIRO }));
  const caixaPergunta = await caixaDe(painelDaVista(pagina).locator('p.painel-frase', { hasText: 'Apagar mesmo assim?' }));
  confere(caixaRecado !== null, `45f. c. o recado "${MSG_CONFIRME_PRIMEIRO}" aparece`);
  confere(
    caixaRecado !== null && caixaPergunta !== null && caixaRecado.y < caixaPergunta.y,
    `45f. c. o recado fica acima da frase da pergunta (y ${JSON.stringify(caixaRecado?.y)} e ${JSON.stringify(caixaPergunta?.y)})`,
  );

  // d. "Voltar" mantém o 100 no campo; "Cancelar" fecha, e o projeto exportado é o de antes.
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(300);
  confere(!(await estaNaPergunta(pagina)), '45f. d. "Voltar" tira a pergunta');
  confere(
    Math.abs((await numeroDoCampo(pagina, 'Do canto esquerdo')) - 100) <= 1,
    `45f. d. "Voltar" mantém o 100 no campo (${await valorDoCampo(pagina, 'Do canto esquerdo')})`,
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '45f. d. "Cancelar" fecha o painel');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '45f. d. "Cancelar" deixa o projeto exportado igual ao de antes');

  // e. dois cliques seguidos a 2 px da borda direita do "Apagar" do rodapé não tiram B do projeto.
  await tocarNaParedeDeCima(pagina, TOQUE_NO_B);
  const caixaApagar = await botaoDoPainel(pagina, 'Apagar').boundingBox();
  const x = caixaApagar.x + caixaApagar.width - 2;
  const y = caixaApagar.y + caixaApagar.height / 2;
  await pagina.mouse.click(x, y);
  await pagina.mouse.click(x, y);
  await pagina.waitForTimeout(300);
  confere(moveisDoProjeto(await exportarProjeto(pagina)).some(ehOB), '45f. e. dois cliques a 2 px da borda direita de "Apagar" não tiram B do projeto');

  // f. "Apagar" e, na pergunta, "Apagar" de novo: sobram 2 móveis, iguais aos do arquivo (por id); "Desfazer" devolve igual.
  await tocarNaParedeDeCima(pagina, TOQUE_NO_B);
  await botaoDoPainel(pagina, 'Apagar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta(pagina), '45f. f. "Apagar" põe a pergunta antes de apagar');
  await botaoDoPainel(pagina, 'Apagar').click();
  confere(await painelSumiu(pagina), '45f. f. a segunda "Apagar", na pergunta, fecha o painel');
  const depois = await exportarProjeto(pagina);
  confere(moveisDoProjeto(depois).length === 2, `45f. f. sobram 2 móveis (${moveisDoProjeto(depois).length})`);
  const idsSemB = Object.keys(antes.moveis).filter((id) => !ehOB(antes.moveis[id])).sort();
  confere(isDeepStrictEqual(Object.keys(depois.moveis).sort(), idsSemB), '45f. f. sobram os ids de A e do L, sem B');
  confere(
    idsSemB.every((id) => isDeepStrictEqual(depois.moveis[id], antes.moveis[id])),
    '45f. f. cada móvel que sobra sai igual ao do arquivo',
  );
  if ((await pagina.locator('section.vista-parede').count()) === 0) await abrirVistaDaPlanta(pagina, ...PAREDE_DE_CIMA);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '45f. f. "Desfazer" devolve o projeto igual ao do arquivo');
});

// ---- Blocos 46 a 46h (M3b-2, contratos Q2, Q3b, Q3d e Q3e): tocar numa divisória ou prateleira abre o painel dela, com o vão livre,
// a cota e "Tirar". Ajudantes: o balcão exato com a divisória (`RISCO_DIVISORIA`) e, se pedido, a prateleira no vão da
// direita (`P46_PRATELEIRA`), que a divisória leva junto. ----
// Abre a vista da parede de baixo se ela saiu (a exportação troca de aba e pode fechá-la).
async function abrirVistaSeFechada(pagina) {
  if ((await pagina.locator('section.vista-parede').count()) === 0) await abrirVistaEm(pagina, ...POR_DENTRO_DA_PAREDE_DE_BAIXO);
}

const P46_TOQUE_DIVISORIA = [897, 500];
const P46_TOQUE_VAO = [700, 400];
const P46_PRATELEIRA = [[950, 453.5], [1250, 453.5]];
const P46_TOQUE_PRATELEIRA = [1100, 453.5];
const P46_FRASE_300 = 'Divisória com 300 mm livres à esquerda. Desfazer volta atrás.';
const P46_FRASE_200_PRATELEIRA = 'Prateleira com 200 mm livres embaixo. Desfazer volta atrás.';
const P46_PERGUNTA = 'Tirar a divisória leva junto 1 prateleira.';

// O valor do campo da peça tocada, como número (o campo do painel da peça é o único).
const valorDaPeca = async (pagina) =>
  Number((await painelDaVista(pagina).locator('button.campo-medida strong').first().innerText()).replace(',', '.'));

// O balcão exato com a divisória e, se `prateleira`, a prateleira no vão da direita. Sai com o desenho desligado e a
// vista aberta.
async function balcaoComDivisoria(pagina, { prateleira = false } = {}) {
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await criarBalcaoExato(pagina);
  await riscarNaVista(pagina, RISCO_DIVISORIA, { tremor: false });
  await esperarPecas(pagina, 1);
  if (prateleira) {
    await riscarNaVista(pagina, P46_PRATELEIRA, { tremor: false });
    await esperarPecas(pagina, 2);
  }
  await desligarDesenho(pagina);
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
}

// Toca na prateleira pela forma: a peça mais larga que alta (a divisória é alta e fina). Espera o painel.
async function tocarPrateleiraNaVista(pagina) {
  const centro = await pagina.evaluate(() => {
    const r = [...document.querySelectorAll('svg.vista-da-parede rect.peca-do-movel')].find((e) => {
      const b = e.getBoundingClientRect();
      return b.width > b.height;
    });
    if (!r) return null;
    const b = r.getBoundingClientRect();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  });
  confere(centro !== null, '46. há uma prateleira desenhada para tocar');
  if (centro) await tocarPx(pagina, centro.x, centro.y);
  await esperarPainel(pagina);
}

// Os botões do rodapé: inteiros na janela, numa linha só, e com o próprio botão no centro (nada por cima).
async function conferirRodape46(pagina, tamanho, nomes, rotulo) {
  const caixas = await Promise.all(nomes.map((nome) => botaoDoPainel(pagina, nome).boundingBox()));
  confere(
    caixas.every((c) => c !== null && c.x >= 0 && c.y >= 0 && c.x + c.width <= tamanho.width && c.y + c.height <= tamanho.height),
    `46f. ${rotulo}: ${nomes.join(', ')} inteiros dentro da janela (${JSON.stringify(caixas)})`,
  );
  confere(
    caixas.every((c) => c !== null && Math.abs(c.y - caixas[0].y) <= 1),
    `46f. ${rotulo}: ${nomes.join(', ')} numa linha só (y ${caixas.map((c) => (c ? Math.round(c.y) : 'sem caixa')).join(', ')})`,
  );
  for (const nome of nomes) {
    const cobertoPor = await pagina.evaluate((texto) => {
      const b = [...document.querySelectorAll('section.painel-croqui button')].find((e) => e.textContent.trim() === texto);
      if (!b) return 'sem o botão';
      const r = b.getBoundingClientRect();
      const el = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      if (!el) return 'fora da tela';
      return el === b || b.contains(el) ? 'ok' : `coberto por ${el.tagName}.${el.className}`;
    }, nome);
    confere(cobertoPor === 'ok', `46f. ${rotulo}: no centro de "${nome}" está o próprio botão (${cobertoPor})`);
  }
}

await bloco('46 balcão, divisória em pé: tocar nela abre "Divisória" com o vão livre; 300 e Enter corrigem; "Desfazer" devolve igual', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Divisoria tocada');
  await balcaoComDivisoria(pagina);
  const antes = await exportarProjeto(pagina);
  await abrirVistaSeFechada(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Divisória', `46. tocar na divisória abre o painel "Divisória" (${await tituloDoPainel(pagina)})`);
  confere((await pagina.locator('section.vista-parede g[data-cota-da-peca]').count()) === 1, '46. a cota da divisória aparece na vista');
  confere(await temTeclado(pagina), '46. o campo da divisória tem o teclado à vista');
  confere((await botaoDoPainel(pagina, 'Tirar').count()) === 1, '46. o painel da divisória tem "Tirar"');

  await digitarNoTeclado(pagina, '300');
  await pagina.evaluate(() => document.activeElement?.blur?.());
  await pagina.keyboard.press('Enter');
  confere(await painelSumiu(pagina), '46. 300 e Enter fecham o painel da divisória');
  await esperarTexto(pagina, 'Divisória com 300', 10_000).catch(() => {});
  const faixa = (await textoDaFaixa(pagina)).trim();
  confere(faixa === P46_FRASE_300, `46. a faixa diz exatamente "${P46_FRASE_300}" (${faixa})`);
  const depois = await exportarProjeto(pagina);
  confere(!isDeepStrictEqual(antes, depois), '46. o projeto exportado mudou');

  await abrirVistaSeFechada(pagina);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '46. "Desfazer" devolve o projeto igual ao de antes');
});

await bloco('46b prateleira na parte direita da divisória: tocar, corrigir para 200 e tirar sem pergunta ("Prateleira tirada.")', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Prateleira tocada');
  await balcaoComDivisoria(pagina, { prateleira: true });
  await abrirVistaSeFechada(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_PRATELEIRA);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Prateleira', `46b. tocar na prateleira abre o painel "Prateleira" (${await tituloDoPainel(pagina)})`);

  await digitarNoTeclado(pagina, '200');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '46b. "Confirmar" fecha o painel da prateleira');
  await esperarTexto(pagina, 'Prateleira com 200', 10_000).catch(() => {});
  const faixa = (await textoDaFaixa(pagina)).trim();
  confere(faixa === P46_FRASE_200_PRATELEIRA, `46b. a faixa diz "${P46_FRASE_200_PRATELEIRA}" (${faixa})`);
  confere((await contarPecas(pagina)) === 2, '46b. depois da correção, a divisória e a prateleira seguem à vista');

  // Tirar a prateleira não tem pergunta: ela não leva nada junto.
  await abrirVistaSeFechada(pagina);
  await tocarPrateleiraNaVista(pagina);
  await botaoDoPainel(pagina, 'Tirar').click();
  confere(await painelSumiu(pagina), '46b. "Tirar" na prateleira fecha o painel na hora, sem pergunta');
  confere((await textoDaFaixa(pagina)).includes('Prateleira tirada. Desfazer volta atrás.'), '46b. a faixa diz "Prateleira tirada. Desfazer volta atrás."');
  await esperarPecas(pagina, 1);
  confere((await contarPecas(pagina)) === 1, '46b. depois de tirar a prateleira, só a divisória segue à vista');
});

await bloco('46c com a prateleira: "Tirar" na divisória pergunta; "Voltar" volta com 250; dois cliques no "Tirar" não tiram; "Tirar assim mesmo" tira as duas; um "Desfazer" devolve as duas', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Divisoria com prateleira');
  await balcaoComDivisoria(pagina, { prateleira: true });
  await abrirVistaSeFechada(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);

  // Sem medida digitada: com a pergunta de "Tirar" na tela, tocar no vão e na prateleira a mantém e o painel segue
  // "Divisória". "Voltar" e "Cancelar" fecham.
  await botaoDoPainel(pagina, 'Tirar').click();
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes(P46_PERGUNTA), '46c. sem medida, "Tirar" na divisória pergunta');
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(P46_PERGUNTA) && (await tituloDoPainel(pagina)) === 'Divisória',
    '46c. sem medida, com a pergunta, tocar no vão a mantém e o painel segue "Divisória"',
  );
  await tocarNaVista(pagina, ...P46_TOQUE_PRATELEIRA);
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(P46_PERGUNTA) && (await tituloDoPainel(pagina)) === 'Divisória',
    '46c. sem medida, com a pergunta, tocar na prateleira a mantém e o painel segue "Divisória"',
  );
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(300);
  confere(!(await textoDoPainel(pagina)).includes(P46_PERGUNTA), '46c. sem medida, "Voltar" tira a pergunta');
  await botaoDoPainel(pagina, 'Cancelar').click();
  confere(await painelSumiu(pagina), '46c. sem medida, "Cancelar" fecha o painel da divisória');

  // Com 250 digitado: reabre a divisória e digita a medida.
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);
  await digitarNoTeclado(pagina, '250');

  await botaoDoPainel(pagina, 'Tirar').click();
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes(P46_PERGUNTA), `46c. "Tirar" na divisória pergunta "${P46_PERGUNTA}"`);
  confere((await painelDaVista(pagina).locator('button.campo-medida').count()) === 0, '46c. com a pergunta, não há campo de medida');
  // Passo 3 (contrato Q3e): com a pergunta na tela, tocar no corpo do móvel longe das peças (o vão à esquerda da
  // divisória) e tocar na prateleira mantêm a pergunta, sem recado novo no painel.
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes(P46_PERGUNTA), '46c. com a pergunta, tocar no corpo do móvel longe das peças a mantém');
  confere((await recadoDoPainel(pagina)) === '', `46c. com a pergunta, tocar no corpo do móvel longe das peças não põe recado (${await recadoDoPainel(pagina)})`);
  await tocarNaVista(pagina, ...P46_TOQUE_PRATELEIRA);
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes(P46_PERGUNTA), '46c. com a pergunta, tocar na prateleira a mantém');
  confere((await recadoDoPainel(pagina)) === '', `46c. com a pergunta, tocar na prateleira não põe recado (${await recadoDoPainel(pagina)})`);

  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(300);
  confere(!(await textoDoPainel(pagina)).includes(P46_PERGUNTA), '46c. "Voltar" tira a pergunta');
  const valor = await valorDaPeca(pagina);
  confere(Math.abs(valor - 250) <= 0.5, `46c. "Voltar" volta com o 250 digitado (${valor})`);

  // Dois cliques seguidos a 2 px da borda direita do "Tirar": o primeiro põe a pergunta, o segundo não tira nada.
  const caixaTirar = await botaoDoPainel(pagina, 'Tirar').boundingBox();
  const x = caixaTirar.x + caixaTirar.width - 2;
  const y = caixaTirar.y + caixaTirar.height / 2;
  await pagina.mouse.click(x, y);
  await pagina.mouse.click(x, y);
  await pagina.waitForTimeout(300);
  confere(
    (await contarPecas(pagina)) === 2 && !(await textoDaFaixa(pagina)).includes('tirada'),
    '46c. dois cliques seguidos a 2 px da borda direita de "Tirar" não tiram a divisória',
  );
  // Depois dos dois cliques a pergunta pode ter saído (o segundo caiu no "Voltar"): aí o "Tirar" a põe de novo.
  if (!(await textoDoPainel(pagina)).includes(P46_PERGUNTA)) {
    await botaoDoPainel(pagina, 'Tirar').click();
    await pagina.waitForTimeout(300);
  }
  confere((await textoDoPainel(pagina)).includes(P46_PERGUNTA), '46c. a pergunta volta com um "Tirar" depois dos dois cliques');

  await botaoDoPainel(pagina, 'Tirar assim mesmo').click();
  confere(await painelSumiu(pagina), '46c. "Tirar assim mesmo" fecha o painel');
  await esperarPecas(pagina, 0);
  confere((await contarPecas(pagina)) === 0, '46c. "Tirar assim mesmo" tira a divisória e a prateleira');
  confere((await textoDaFaixa(pagina)).includes('Divisória tirada. Desfazer volta atrás.'), '46c. a faixa diz "Divisória tirada. Desfazer volta atrás."');

  await abrirVistaSeFechada(pagina);
  await botaoDaVista(pagina, 'Desfazer').click();
  await esperarPecas(pagina, 2);
  confere((await contarPecas(pagina)) === 2, '46c. um "Desfazer" devolve as duas peças à vista');
  const receita = await receitaDoMovel(pagina);
  confere(temVaoDividido(receita) && temPrateleiraFixa(receita), '46c. o "Desfazer" devolve a divisória e a prateleira no projeto');

  // Acréscimo (contrato Q3d, passo 6a): a divisória com prateleira dos DOIS lados. Risca-se outra prateleira no vão da
  // esquerda, na altura da do vão da direita. Tocar 8 px fora da chapa da divisória, de cada lado, abre "Divisória".
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, RISCO_PRATELEIRA, { tremor: false });
  await esperarPecas(pagina, 3);
  await desligarDesenho(pagina);
  await abrirVistaSeFechada(pagina);
  confere((await contarPecas(pagina)) === 3, `46c. acréscimo. há a divisória e as duas prateleiras desenhadas (${await contarPecas(pagina)})`);
  const medidasDaDivisoria = await pagina.evaluate(() => {
    const caixas = [...document.querySelectorAll('svg.vista-da-parede rect.peca-do-movel')].map((e) => {
      const b = e.getBoundingClientRect();
      return { esquerda: b.left, direita: b.right, topo: b.top, base: b.bottom };
    });
    const divisoria = caixas.find((c) => c.base - c.topo > c.direita - c.esquerda) ?? null;
    const prateleiras = caixas.filter((c) => c.direita - c.esquerda > c.base - c.topo).map((c) => (c.topo + c.base) / 2);
    return { divisoria, prateleiras };
  });
  const div = medidasDaDivisoria.divisoria;
  confere(div !== null, '46c. acréscimo. a chapa da divisória está desenhada');
  if (div !== null) {
    // 1/4 do vão livre, em px, tem de passar de 9: senão os 8 px de fora da chapa não cairiam na zona de toque.
    const [esquerdaDoBalcao] = await naVista(pagina, 503.4, 435);
    const [direitaDoBalcao] = await naVista(pagina, 1303.4, 435);
    const vaoEsquerdo = div.esquerda - esquerdaDoBalcao;
    const vaoDireito = direitaDoBalcao - div.direita;
    const umQuarto = Math.min(vaoEsquerdo, vaoDireito) / 4;
    confere(
      umQuarto > 9,
      `46c. acréscimo. 1/4 do vão livre, em px, é maior que 9: vão esquerdo ${vaoEsquerdo.toFixed(1)} px, vão direito ${vaoDireito.toFixed(1)} px, 1/4 do menor = ${umQuarto.toFixed(1)} px`,
    );
    // Um ponto da chapa mais de 30 px acima ou abaixo de cada prateleira: a folga de toque de uma prateleira é de no
    // máximo 22 px de cada lado, e 30 deixa 8 px de sobra.
    const longe = (y) => medidasDaDivisoria.prateleiras.every((p) => Math.abs(y - p) > 30);
    const yDoToque = [0.1, 0.2, 0.3, 0.8, 0.9].map((f) => div.topo + f * (div.base - div.topo)).find(longe);
    confere(yDoToque !== undefined, '46c. acréscimo. há um ponto da chapa mais de 30 px longe das prateleiras');
    if (yDoToque !== undefined) {
      for (const [lado, x] of [['esquerda', div.esquerda - 8], ['direita', div.direita + 8]]) {
        await tocarPx(pagina, x, yDoToque);
        await pagina.waitForTimeout(400);
        const titulo = (await painelDaVista(pagina).count()) > 0 ? await tituloDoPainel(pagina) : '';
        confere(titulo === 'Divisória', `46c. acréscimo. 8 px à ${lado} da chapa abre "Divisória" (${titulo})`);
        if (titulo === 'Divisória') {
          await botaoDoPainel(pagina, 'Cancelar').click();
          await painelSumiu(pagina);
        }
      }
    }
  }
});

await bloco('46d tocar no vão abre o móvel; a divisória com o painel do móvel troca; "Medidas do móvel" com 5 digitado recusa; o risco com o desenho ligado também', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Vao e movel');
  await balcaoComDivisoria(pagina);
  await abrirVistaSeFechada(pagina);
  // O desenho liga com o painel fechado (com painel aberto, o botão some), e fica ligado para o risco do fim.
  await ligarDesenho(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `46d. tocar no meio do vão abre o móvel "Balcão" (${await tituloDoPainel(pagina)})`);

  // Sem medida digitada, tocar na divisória troca de painel.
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Divisória', `46d. tocar na divisória com o painel do móvel troca para "Divisória" (${await tituloDoPainel(pagina)})`);

  // (a) Sem medida digitada, "Medidas do móvel" troca para o painel "Balcão": a cota do móvel na vista, e a da peça não.
  await botaoDoPainel(pagina, 'Medidas do móvel').click();
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `46d. a. "Medidas do móvel" sem medida troca para "Balcão" (${await tituloDoPainel(pagina)})`);
  confere((await pagina.locator('section.vista-parede g.cotas-do-movel g.cota[data-cota-do-movel]').count()) > 0, '46d. a. a cota do móvel aparece na vista');
  confere((await pagina.locator('section.vista-parede g[data-cota-da-peca]').count()) === 0, '46d. a. a cota da peça não aparece na vista');

  // (b) No painel do móvel, com 900 digitado na largura, tocar na divisória recusa com "Confirme ou cancele a medida
  // primeiro."; o painel do móvel fica e o 900 também.
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await pagina.waitForTimeout(300);
  confere(
    (await tituloDoPainel(pagina)) === 'Balcão' && (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    `46d. b. tocar na divisória com 900 digitado recusa com "${MSG_CONFIRME_PRIMEIRO}" (${await recadoDoPainel(pagina)})`,
  );
  confere(Math.abs((await numeroDoCampo(pagina, 'Largura')) - 900) <= 1, `46d. b. o 900 fica na largura (${await valorDoCampo(pagina, 'Largura')})`);
  // Cancelar tira o 900 e fecha o painel do móvel; a divisória volta a abrir o painel dela para o resto do bloco.
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);

  // Com 5 digitado, "Medidas do móvel" recusa e o painel da divisória fica.
  await digitarNoTeclado(pagina, '5');
  await botaoDoPainel(pagina, 'Medidas do móvel').click();
  await pagina.waitForTimeout(300);
  confere(
    (await tituloDoPainel(pagina)) === 'Divisória' && (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    `46d. "Medidas do móvel" com 5 digitado recusa com "${MSG_CONFIRME_PRIMEIRO}" (${await recadoDoPainel(pagina)})`,
  );
  confere((await valorDaPeca(pagina)) === 5, '46d. o 5 digitado fica no campo da divisória');

  // Com o desenho ligado, um risco reto que poria a prateleira é recusado com o painel aberto e 5 digitado.
  confere(await desenhoLigado(pagina), '46d. o desenho segue ligado com o painel da divisória aberto');
  await riscarNaVista(pagina, P46_PRATELEIRA, { tremor: false });
  await pagina.waitForTimeout(300);
  confere(
    (await recadoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO),
    `46d. o risco, com o painel da divisória e o 5 digitado, mostra "${MSG_CONFIRME_PRIMEIRO}" (${await recadoDoPainel(pagina)})`,
  );
  confere((await valorDaPeca(pagina)) === 5 && (await tituloDoPainel(pagina)) === 'Divisória', '46d. depois do risco recusado, o 5 e o painel da divisória ficam');
});

// 46e (M3b-2, contrato Q3e, passo 4): na parede de cima do arquivo do Windows, o contorno de dentro de B cabe no
// retângulo de B (x de 1400 a 2000 mm; a altura vem das peças dele, na mesma faixa), e tocar no centro do contorno abre
// "Balcão", sem painel de peça.
await bloco('46e contorno de dentro de B: cabe no retângulo de B, e tocar no centro abre "Balcão" sem painel de peça', async (contexto, erros) => {
  const pagina = await abrirParedeDoWindows(contexto, erros);
  await abrirVistaDaPlanta(pagina, ...PAREDE_DE_CIMA);
  const [esquerda] = await naVista(pagina, 1400, 435);
  const [direita] = await naVista(pagina, 2000, 435);
  // Os contornos de dentro com o centro entre 1400 e 2000 mm (na tela, pelas duas colunas de `naVista`).
  const medidas = await pagina.evaluate(([esq, dir]) => {
    const pelaFaixa = (b) => (b.left + b.right) / 2 >= esq && (b.left + b.right) / 2 <= dir;
    const contornos = [...document.querySelectorAll('section.vista-parede rect.contorno-de-dentro')].map((e) => e.getBoundingClientRect()).filter(pelaFaixa);
    return {
      contornos: contornos.map((b) => ({ esquerda: b.left, direita: b.right, topo: b.top, base: b.bottom, x: (b.left + b.right) / 2, y: (b.top + b.bottom) / 2 })),
    };
  }, [esquerda, direita]);
  confere(medidas.contornos.length >= 1, `46e. há .contorno-de-dentro na faixa de B (${medidas.contornos.length})`);
  if (medidas.contornos.length >= 1) {
    // Tocar no centro do contorno abre "Balcão" (o móvel), e nenhum painel de peça.
    const alvo = medidas.contornos[0];
    await tocarPx(pagina, alvo.x, alvo.y);
    await esperarPainel(pagina);
    confere((await tituloDoPainel(pagina)) === 'Balcão', `46e. tocar no centro do contorno de dentro abre "Balcão" (${await tituloDoPainel(pagina)})`);
    confere(Math.abs((await numeroDoCampo(pagina, 'Do canto esquerdo')) - 1400) <= 1, '46e. o painel é o de B (canto esquerdo 1400)');
    confere((await pagina.locator('section.vista-parede g[data-cota-da-peca]').count()) === 0, '46e. nenhum painel de peça: sem cota de peça na vista');
    // O retângulo de B é o `rect.item-selecionado` que o painel do móvel desenha: cada contorno de dentro cabe nele.
    const retangulo = await caixaDe(pagina.locator('section.vista-parede rect.item-selecionado'));
    confere(retangulo !== null, '46e. o painel do móvel desenha o retângulo de B (rect.item-selecionado)');
    for (const c of medidas.contornos) {
      confere(
        retangulo !== null &&
          c.esquerda >= retangulo.x - 1 &&
          c.direita <= retangulo.x + retangulo.width + 1 &&
          c.topo >= retangulo.y - 1 &&
          c.base <= retangulo.y + retangulo.height + 1,
        `46e. o contorno de dentro cabe no retângulo de B (${JSON.stringify(c)} em ${JSON.stringify(retangulo)})`,
      );
    }
  }
});

await bloco('46f cotas, teclado e os três botões do rodapé inteiros em 1180x820, 820x1180 e 1024x768; capturas da divisória e da pergunta', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Layout da divisoria');
  await balcaoComDivisoria(pagina, { prateleira: true });
  for (const tamanho of TELAS_43E) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await abrirVistaSeFechada(pagina);
    await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
    await esperarPainel(pagina);
    confere((await pagina.locator('section.vista-parede g[data-cota-da-peca]').count()) === 1, `46f. ${rotulo}: a cota da divisória está na vista`);
    const caixaTeclado = await pagina.getByRole('group', { name: 'Teclado da medida' }).boundingBox();
    confere(
      caixaTeclado !== null && caixaTeclado.x >= 0 && caixaTeclado.y >= 0 && caixaTeclado.x + caixaTeclado.width <= tamanho.width && caixaTeclado.y + caixaTeclado.height <= tamanho.height,
      `46f. ${rotulo}: o teclado inteiro dentro da janela (${JSON.stringify(caixaTeclado)})`,
    );
    await conferirRodape46(pagina, tamanho, ['Tirar', 'Cancelar', 'Confirmar'], rotulo);
    conferirTeclas43e(await medidasDoTecladoNoPainel(pagina), `46f. ${rotulo}`);
    if (tamanho.width === 1180) await capturar(pagina, 'parede-46-divisoria-1180.png');

    // Com a pergunta na tela (a divisória leva a prateleira): "Voltar" e "Tirar assim mesmo" inteiros.
    if (tamanho.width === 820) {
      await botaoDoPainel(pagina, 'Tirar').click();
      await pagina.waitForTimeout(300);
      await conferirRodape46(pagina, tamanho, ['Voltar', 'Tirar assim mesmo'], `${rotulo} (pergunta)`);
      await capturar(pagina, 'parede-46-pergunta-820.png');
      await botaoDoPainel(pagina, 'Voltar').click();
      await pagina.waitForTimeout(300);
    }
    await botaoDoPainel(pagina, 'Cancelar').click();
    await painelSumiu(pagina);
  }
});

// 46g (M3b-2, contrato Q3d): peça que não cabe. Parede de cima do mesmo arquivo, balcão A com uma divisória que não cabe
// (o motor a põe com o vão à esquerda fora do móvel): nada desenhado nele; o painel do móvel diz "1 divisória não cabe
// neste móvel." e tem "Ver", que abre a divisória com a frase de que ela não cabe.
const FRASE_NAO_CABE_UMA = '1 divisória não cabe neste móvel.';
const FRASE_NAO_CABE_PECA = 'Esta divisória não cabe no móvel. Corrija a medida ou tire.';
const FRASE_200_DIVISORIA = 'Divisória com 200 mm livres à esquerda. Desfazer volta atrás.';
const FRASE_DIVISORIA_TIRADA = 'Divisória tirada. Desfazer volta atrás.';

await bloco('46g peça que não cabe: nada desenhado em A; "Ver" abre a divisória com a frase; 200 e "Confirmar" põem a peça; "Desfazer" tira; 100 recusa "Ver"; "Tirar" tira; o L tem contorno e abre o móvel', async (contexto, erros) => {
  const pagina = await abrirParedeDoWindows(contexto, erros);
  const antes = await exportarProjeto(pagina);
  await tocarNaParedeDeCima(pagina, TOQUE_NO_A);

  // a. nenhuma peça desenhada em A; o painel dele diz a frase e tem "Ver".
  confere((await contarPecas(pagina)) === 0, `46g. a. nenhuma peça desenhada na parede de cima (${await contarPecas(pagina)})`);
  confere(Math.abs((await numeroDoCampo(pagina, 'Do canto esquerdo')) - 500) <= 1, '46g. a. o painel é o de A (canto esquerdo 500)');
  confere((await textoDoPainel(pagina)).includes(FRASE_NAO_CABE_UMA), `46g. a. o painel de A diz "${FRASE_NAO_CABE_UMA}"`);
  confere((await botaoDoPainel(pagina, 'Ver').count()) === 1, '46g. a. o painel de A tem "Ver"');

  // b. captura com um campo ativo (teclado) em 1180 x 820, com o rodapé (`conferirRodape46`) e as teclas "0" e "," do
  // teclado (`conferirTeclas43e`) conferidos aqui (contrato Q3e, passo 6).
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await pagina.waitForTimeout(300);
  confere(await temTeclado(pagina), '46g. b. com o campo ativo, o teclado aparece');
  await capturar(pagina, 'parede-46g-nao-cabe-1180.png');
  const caixaTecladoA = await pagina.getByRole('group', { name: 'Teclado da medida' }).boundingBox();
  confere(
    caixaTecladoA !== null && caixaTecladoA.x >= 0 && caixaTecladoA.y >= 0 && caixaTecladoA.x + caixaTecladoA.width <= 1180 && caixaTecladoA.y + caixaTecladoA.height <= 820,
    `46g. b. o teclado inteiro na janela 1180 x 820 (${JSON.stringify(caixaTecladoA)})`,
  );
  await conferirRodape46(pagina, { width: 1180, height: 820 }, ['Apagar', 'Cancelar', 'Confirmar'], '1180 x 820 com o campo ativo');
  conferirTeclas43e(await medidasDoTecladoNoPainel(pagina), '46g. b. 1180 x 820 com o campo ativo');
  await pagina.evaluate(() => document.activeElement?.blur?.());
  await pagina.waitForTimeout(300);

  // c. "Ver" abre "Divisória" com a frase da peça que não cabe.
  await botaoDoPainel(pagina, 'Ver').click();
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Divisória', `46g. c. "Ver" abre o painel "Divisória" (${await tituloDoPainel(pagina)})`);
  confere((await textoDoPainel(pagina)).includes(FRASE_NAO_CABE_PECA), `46g. c. o painel da divisória diz "${FRASE_NAO_CABE_PECA}"`);

  // d. 200 e "Confirmar": a faixa diz a frase; há 1 peça desenhada em A; o painel de A não tem mais a frase nem "Ver".
  await digitarNoTeclado(pagina, '200');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '46g. d. "Confirmar" fecha o painel da divisória');
  await esperarTexto(pagina, 'Divisória com 200', 10_000).catch(() => {});
  const faixa = (await textoDaFaixa(pagina)).trim();
  confere(faixa === FRASE_200_DIVISORIA, `46g. d. a faixa diz exatamente "${FRASE_200_DIVISORIA}" (${faixa})`);
  await esperarPecas(pagina, 1);
  confere((await contarPecas(pagina)) === 1, `46g. d. agora há 1 peça desenhada em A (${await contarPecas(pagina)})`);
  await tocarNaParedeDeCima(pagina, TOQUE_NO_A);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `46g. d. o painel de A tem o título "Balcão" (${await tituloDoPainel(pagina)})`);
  confere(
    !(await textoDoPainel(pagina)).includes(FRASE_NAO_CABE_UMA) && (await botaoDoPainel(pagina, 'Ver').count()) === 0,
    '46g. d. o painel de A não tem mais a frase nem "Ver"',
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // e. "Desfazer" na vista: volta a frase, some a peça, e o projeto é o do arquivo.
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere((await contarPecas(pagina)) === 0, `46g. e. "Desfazer" tira a peça (${await contarPecas(pagina)} peças)`);
  await tocarNaParedeDeCima(pagina, TOQUE_NO_A);
  confere(
    (await textoDoPainel(pagina)).includes(FRASE_NAO_CABE_UMA) && (await botaoDoPainel(pagina, 'Ver').count()) === 1,
    '46g. e. "Desfazer" devolve a frase e o "Ver" no painel de A',
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '46g. e. "Desfazer" devolve o projeto igual ao do arquivo');

  // f. com 100 digitado num campo de A, "Ver" recusa com "Confirme ou cancele a medida primeiro."; o 100 fica.
  await tocarNaParedeDeCima(pagina, TOQUE_NO_A);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '100');
  await pagina.evaluate(() => document.activeElement?.blur?.());
  await botaoDoPainel(pagina, 'Ver').click();
  await pagina.waitForTimeout(300);
  confere((await tituloDoPainel(pagina)) !== 'Divisória', '46g. f. com 100 digitado, "Ver" não abre a divisória');
  confere((await textoDoPainel(pagina)).includes(MSG_CONFIRME_PRIMEIRO), `46g. f. "Ver" com 100 recusa com "${MSG_CONFIRME_PRIMEIRO}"`);
  confere(
    Math.abs((await numeroDoCampo(pagina, 'Do canto esquerdo')) - 100) <= 1,
    `46g. f. o 100 fica no campo (${await valorDoCampo(pagina, 'Do canto esquerdo')})`,
  );

  // g. "Ver" e "Tirar": a faixa diz "Divisória tirada. Desfazer volta atrás."; o painel de A fica sem a frase.
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  await tocarNaParedeDeCima(pagina, TOQUE_NO_A);
  await botaoDoPainel(pagina, 'Ver').click();
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Tirar').click();
  await esperarTexto(pagina, 'Divisória tirada', 10_000).catch(() => {});
  confere(
    (await textoDaFaixa(pagina)).includes(FRASE_DIVISORIA_TIRADA),
    `46g. g. a faixa diz "${FRASE_DIVISORIA_TIRADA}" (${(await textoDaFaixa(pagina)).trim()})`,
  );
  await painelSumiu(pagina);
  await tocarNaParedeDeCima(pagina, TOQUE_NO_A);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `46g. g. o painel de A tem o título "Balcão" (${await tituloDoPainel(pagina)})`);
  confere(
    !(await textoDoPainel(pagina)).includes(FRASE_NAO_CABE_UMA) && (await botaoDoPainel(pagina, 'Ver').count()) === 0,
    '46g. g. o painel de A fica sem a frase nem "Ver"',
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  // h. na parede de baixo, o L mostra pelo menos 1 contorno de dentro, e tocar nele abre o painel do MÓVEL.
  await exportarProjeto(pagina);
  // A exportação não fecha a vista da parede de cima: volta à planta pelo botão, para tocar na parede de baixo.
  if ((await pagina.locator('section.vista-parede').count()) > 0) {
    await pagina.getByRole('button', { name: 'Voltar para a planta', exact: true }).click();
    await pagina.waitForTimeout(300);
  }
  await abrirVistaDaPlanta(pagina, 2000, -45);
  const contornos = await pagina.locator('section.vista-parede rect.contorno-de-dentro').count();
  confere(contornos >= 1, `46g. h. o L mostra pelo menos 1 .contorno-de-dentro (${contornos})`);
  const centro = await pagina.evaluate(() => {
    const r = document.querySelector('section.vista-parede rect.contorno-de-dentro');
    if (!r) return null;
    const b = r.getBoundingClientRect();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  });
  if (centro) await tocarPx(pagina, centro.x, centro.y);
  await esperarPainel(pagina);
  confere(
    (await botaoDoPainel(pagina, 'Apagar').count()) === 1 && (await botaoDoPainel(pagina, 'Tirar').count()) === 0,
    '46g. h. tocar no contorno de dentro do L abre o painel do móvel (com "Apagar", sem "Tirar")',
  );
});

// 46h (M3b-2, contrato Q3e): móvel largo (1200 a 3800) em 1180 x 820, com uma divisória com 300 mm livres à esquerda.
// O painel da peça não cruza a divisória desenhada (`rect.peca-do-movel`) nem o texto da cota dela (`g[data-cota-da-peca]`).
const CONTORNO_BALCAO_LARGO_46H = [[1203.4, 42], [3803.4, 42], [3803.4, 866.6], [1203.4, 866.6], [1203.4, 42]];
const RISCO_DIVISORIA_LARGA_46H = [[1530, 250], [1530, 750]];
const SE_CRUZAM_46H = (a, b) => Boolean(a && b) && a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
await bloco('46h móvel largo (1200 a 3800) em 1180 x 820: o painel da divisória não cruza a divisória nem a cota dela', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Movel largo');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_LARGO_46H, { tremor: false });
  await esperarPainel(pagina);
  await botaoDoPainel(pagina, 'Criar').click();
  await esperarTexto(pagina, 'Balcão criado.', 10_000).catch(() => {});
  await riscarNaVista(pagina, RISCO_DIVISORIA_LARGA_46H, { tremor: false });
  await esperarPecas(pagina, 1);
  await desligarDesenho(pagina);
  await pagina.waitForSelector('section.vista-parede', { timeout: 5_000 });
  await tocarNaVista(pagina, 1530, 500);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Divisória', `46h. tocar na divisória larga abre "Divisória" (${await tituloDoPainel(pagina)})`);
  // O campo diz 300 mm, com ±1. Se o risco der outro valor, digita 300 e confirma, e abre a peça de novo pelo centro
  // dela (ela muda de lugar com a medida nova) antes de medir as caixas.
  if (Math.abs((await valorDaPeca(pagina)) - 300) > 1) {
    await digitarNoTeclado(pagina, '300');
    await botaoDoPainel(pagina, 'Confirmar').click();
    confere(await painelSumiu(pagina), '46h. "Confirmar" com 300 fecha o painel da divisória');
    await esperarPecas(pagina, 1);
    const caixaNova = await pagina.locator('svg.vista-da-parede rect.peca-do-movel').first().boundingBox();
    await tocarPx(pagina, caixaNova.x + caixaNova.width / 2, caixaNova.y + caixaNova.height / 2);
    await esperarPainel(pagina);
    confere((await tituloDoPainel(pagina)) === 'Divisória', `46h. a divisória reaberta pelo centro abre "Divisória" (${await tituloDoPainel(pagina)})`);
  }
  confere(Math.abs((await valorDaPeca(pagina)) - 300) <= 1, `46h. o campo da divisória diz 300 mm, com ±1 (${await valorDaPeca(pagina)})`);
  const caixaPainel = await painelDaVista(pagina).boundingBox();
  const caixaPeca = await pagina.locator('svg.vista-da-parede rect.peca-do-movel').first().boundingBox();
  const caixaCota = await pagina.locator('section.vista-parede g[data-cota-da-peca]').first().boundingBox();
  confere(caixaPeca !== null, `46h. a divisória larga está desenhada (${JSON.stringify(caixaPeca)})`);
  confere(caixaCota !== null, `46h. a cota da divisória larga está na vista (${JSON.stringify(caixaCota)})`);
  confere(!SE_CRUZAM_46H(caixaPainel, caixaPeca), `46h. a caixa do painel não cruza a divisória (${JSON.stringify(caixaPainel)} x ${JSON.stringify(caixaPeca)})`);
  confere(!SE_CRUZAM_46H(caixaPainel, caixaCota), `46h. a caixa do painel não cruza a cota da divisória (${JSON.stringify(caixaPainel)} x ${JSON.stringify(caixaCota)})`);
  await capturar(pagina, 'parede-46h-largo-1180.png');
});


// ---- 47 a 47d (contrato t2-detalhar-parede, iPhone): a cor dos botões e os painéis no celular ----
const COR_DO_NAVEGADOR = 'rgb(0, 0, 0)';
const COR_DO_TEXTO = 'rgb(29, 29, 27)';
const IPHONE_402 = { width: 402, height: 714 };
const TELAS_IPHONE = [IPHONE_402, { width: 375, height: 667 }];

// A cor que o navegador dá a um `button` desabilitado sem classe: medida numa conta à parte, fora da tela, e removida.
async function corDoDesabilitadoDoNavegador(pagina) {
  return pagina.evaluate(() => {
    const b = document.createElement('button');
    b.disabled = true;
    b.textContent = 'medida';
    b.style.cssText = 'position: fixed; left: -9999px; top: 0; color: revert;';
    document.body.appendChild(b);
    const cor = getComputedStyle(b).color;
    b.remove();
    return cor;
  });
}

// Os botões visíveis da página com a cor do navegador (o `button` sem cor): a preta e a do desabilitado sem classe.
// Devolve o texto de cada um.
async function botoesComCorDoNavegador(pagina) {
  const proibidas = [COR_DO_NAVEGADOR, await corDoDesabilitadoDoNavegador(pagina)];
  return pagina.evaluate(
    (cores) =>
      [...document.querySelectorAll('button')]
        .filter((b) => {
          const r = b.getBoundingClientRect();
          const estilo = getComputedStyle(b);
          return r.width > 0 && r.height > 0 && estilo.visibility !== 'hidden' && cores.includes(estilo.color);
        })
        .map((b) => b.textContent.trim().replace(/\s+/g, ' ') || b.getAttribute('aria-label') || '(sem texto)'),
    proibidas,
  );
}

async function conferirCorDosBotoes(pagina, rotulo) {
  const sem = await botoesComCorDoNavegador(pagina);
  confere(
    sem.length === 0,
    `47. ${rotulo}: botão visível com a cor do navegador, preta ou a do desabilitado sem classe (${sem.length}): ${sem.join(' | ')}`,
  );
}

// O próprio botão do painel está no centro dele (nada por cima). Devolve "ok" ou o que cobre.
async function coberturaDoBotao(pagina, nome) {
  return pagina.evaluate((texto) => {
    const b = [...document.querySelectorAll('section.painel-croqui button')].find((e) => e.textContent.trim() === texto);
    if (!b) return 'sem o botão';
    const r = b.getBoundingClientRect();
    const el = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    if (!el) return 'fora da tela';
    return el === b || b.contains(el) ? 'ok' : `coberto por ${el.tagName}.${el.className}`;
  }, nome);
}

// Os botões do painel inteiros na janela, com 44 px de altura ou mais, sem nada por cima; numa linha só se `numaLinha`.
async function conferirBotoes47(pagina, tamanho, nomes, rotulo, { numaLinha = true } = {}) {
  const caixas = await Promise.all(nomes.map((nome) => botaoDoPainel(pagina, nome).boundingBox()));
  confere(
    caixas.every((c) => c !== null && c.x >= 0 && c.y >= 0 && c.x + c.width <= tamanho.width && c.y + c.height <= tamanho.height),
    `47. ${rotulo}: ${nomes.join(', ')} inteiros dentro da janela (${JSON.stringify(caixas)})`,
  );
  if (numaLinha) {
    confere(
      caixas.every((c) => c !== null && Math.abs(c.y - caixas[0].y) <= 1),
      `47. ${rotulo}: ${nomes.join(', ')} numa linha só (y ${caixas.map((c) => (c ? Math.round(c.y) : 'sem caixa')).join(', ')})`,
    );
  }
  confere(
    caixas.every((c) => c !== null && c.height >= 44),
    `47. ${rotulo}: ${nomes.join(', ')} com 44 px de altura ou mais (altura ${caixas.map((c) => (c ? Math.round(c.height) : 'sem caixa')).join(', ')})`,
  );
  for (const nome of nomes) {
    const coberto = await coberturaDoBotao(pagina, nome);
    confere(coberto === 'ok', `47. ${rotulo}: no centro de "${nome}" está o próprio botão (${coberto})`);
  }
}

// O teclado da medida: as 13 teclas (dígitos, vírgula, "⌫" e "Limpar") inteiras, com 44 px ou mais, dentro do miolo,
// acima do rodapé e na janela, e o miolo sem rolar.
async function conferirTeclas47(pagina, tamanho, rotulo) {
  const medidas = await pagina.evaluate(() => {
    const painel = document.querySelector('section.painel-croqui');
    const miolo = painel?.querySelector('.painel-miolo');
    const rodape = painel?.querySelector('.painel-rodape');
    const grupo = painel?.querySelector('[role="group"][aria-label="Teclado da medida"]');
    if (!miolo || !rodape || !grupo) return null;
    const caixa = (el) => {
      const r = el.getBoundingClientRect();
      return {
        topo: r.top,
        base: r.bottom,
        esquerda: r.left,
        direita: r.right,
        altura: r.height,
        texto: el.textContent.trim() || el.getAttribute('aria-label'),
      };
    };
    return {
      teclas: [...grupo.querySelectorAll('button')].map(caixa),
      miolo: caixa(miolo),
      rodape: caixa(rodape),
      rolagem: miolo.scrollTop,
      excesso: miolo.scrollHeight - miolo.clientHeight,
      janela: { largura: innerWidth, altura: innerHeight },
    };
  });
  if (medidas === null) {
    confere(false, `47b. ${rotulo}: sem o painel ou o teclado da medida`);
    return;
  }
  const { miolo, rodape, janela } = medidas;
  console.log(`  47b (informe): ${rotulo}: miolo ${Math.round(miolo.altura)} px com ${medidas.excesso} px de conteúdo que não cabe nele; rodapé a ${Math.round(rodape.altura)} px; janela ${janela.altura} px`);
  const teclas = medidas.teclas;
  const fora = teclas.filter(
    (k) =>
      !(k.esquerda >= 0 && k.direita <= janela.largura && k.topo >= miolo.topo && k.base <= miolo.base && k.base <= rodape.topo && k.base <= janela.altura),
  );
  confere(teclas.length === 13, `47b. ${rotulo}: o teclado tem 13 teclas (${teclas.length})`);
  confere(
    teclas.length > 0 && fora.length === 0,
    `47b. ${rotulo}: as teclas inteiras dentro do miolo e acima do rodapé (fora: ${fora.map((k) => k.texto).join(' ') || 'nenhuma'}; miolo ${JSON.stringify(miolo)}; rodapé a partir de ${Math.round(rodape.topo)})`,
  );
  confere(
    teclas.length > 0 && teclas.every((k) => k.altura >= 44),
    `47b. ${rotulo}: as teclas com 44 px de altura ou mais (a menor ${Math.min(...teclas.map((k) => k.altura)).toFixed(1)} px)`,
  );
  confere(medidas.rolagem === 0, `47b. ${rotulo}: o miolo sem rolar (scrollTop ${medidas.rolagem})`);
}

// O rótulo do campo ("Do canto esquerdo (mm)") numa linha só: a altura do texto fica abaixo de 1,5 linha.
async function rotuloDoCampoEmUmaLinha(pagina, nome, rotulo) {
  const campo = campoDoPainel(pagina, nome);
  confere((await campo.count()) === 1, `47b. ${rotulo}: o campo "${nome} (mm)" está no painel`);
  if ((await campo.count()) !== 1) return;
  const medida = await campo.locator('span').first().evaluate((el) => {
    const estilo = getComputedStyle(el);
    const tamanho = parseFloat(estilo.fontSize);
    return { altura: el.getBoundingClientRect().height, linha: parseFloat(estilo.lineHeight) || tamanho * 1.2 };
  });
  confere(
    medida.altura < 1.5 * medida.linha,
    `47b. ${rotulo}: "${nome} (mm)" numa linha só (altura ${medida.altura.toFixed(1)} px; linha ${medida.linha.toFixed(1)} px)`,
  );
}

await bloco('47 cor dos botões: nenhum botão visível com a cor do navegador no painel do móvel, no da divisória, no "Móvel novo", na grade "Marcar ponto", na planta e na lista de projetos', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  // A lista com um projeto salvo, para os botões de cada linha entrarem na conferência.
  await novoProjeto(pagina, 'Cor lista');
  await irParaALista(pagina);
  await pagina.waitForSelector('article.projeto', { timeout: 10_000 }).catch(() => {});
  confere((await pagina.locator('article.projeto').count()) >= 1, '47. a lista tem o projeto "Cor lista" salvo');
  await conferirCorDosBotoes(pagina, 'lista de projetos com um projeto salvo');
  console.log(`  47 (informe): cor que o navegador dá ao botão desabilitado sem classe: ${await corDoDesabilitadoDoNavegador(pagina)}`);

  await novoProjeto(pagina, 'Cor dos botoes');
  await balcaoComDivisoria(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)) === 'Balcão', `47. o toque no vão abre "Balcão" (${await tituloDoPainel(pagina)})`);
  await conferirCorDosBotoes(pagina, 'painel do móvel');
  const corDoCampo = await pagina.evaluate(() => {
    const c = document.querySelector('section.painel-croqui button.campo-medida');
    return c ? getComputedStyle(c).color : null;
  });
  confere(corDoCampo === COR_DO_TEXTO, `47. .campo-medida com a cor do texto ${COR_DO_TEXTO} (${corDoCampo})`);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);
  await conferirCorDosBotoes(pagina, 'painel da divisória');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);

  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_DIREITA, { tremor: false });
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), `47. o contorno abre "Móvel novo" (${await tituloDoPainel(pagina)})`);
  await conferirCorDosBotoes(pagina, 'painel "Móvel novo"');
  await botaoDaVista(pagina, 'Marcar ponto').click();
  await esperarPainel(pagina);
  confere((await tituloDoPainel(pagina)).includes('Marcar ponto'), `47. "Marcar ponto" abre a grade (${await tituloDoPainel(pagina)})`);
  await conferirCorDosBotoes(pagina, 'grade "Marcar ponto"');

  const planta = await paginaNova(contexto, erros);
  await novoProjeto(planta, 'Cor da planta');
  await salaComAbertura(planta, 'Porta', -1519);
  await botaoDaVista(planta, 'Voltar para a planta').click();
  await planta.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await tocarMm(planta, -1519, -1500);
  await esperarPainel(planta);
  confere(
    (await planta.locator('section[aria-label="Porta na parede"]').count()) === 1,
    '47. tocar na porta na planta abre "Porta na parede"',
  );
  await conferirCorDosBotoes(planta, 'planta com o painel da porta');
  await planta.setViewportSize(IPHONE_402);
  await planta.waitForTimeout(400);
  await conferirCorDosBotoes(planta, 'planta com o painel da porta, 402 x 714');
  await capturar(planta, 'parede-47-planta-402.png');
}, { escala: 2 });

await bloco('47b iPhone: painel do balcão com um campo ativo e sem erro: as teclas inteiras e sem rolar, e "Apagar", "Cancelar" e "Confirmar" numa linha, com 44 px ou mais', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Iphone balcao');
  await balcaoNaSala(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await pagina.waitForTimeout(300);
  for (const tamanho of TELAS_IPHONE) {
    const rotulo = `balcão ${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    confere(await temTeclado(pagina), `47b. ${rotulo}: com o campo ativo, o teclado aparece`);
    confere((await erroDoPainel(pagina)) === '', `47b. ${rotulo}: sem frase de erro (${await erroDoPainel(pagina)})`);
    await conferirTeclas47(pagina, tamanho, rotulo);
    await conferirBotoes47(pagina, tamanho, ['Apagar', 'Cancelar', 'Confirmar'], rotulo);
    if (tamanho.width === 402) {
      await rotuloDoCampoEmUmaLinha(pagina, 'Do canto esquerdo', rotulo);
      await capturar(pagina, 'parede-47-balcao-402.png');
    }
  }
}, { escala: 2 });

await bloco('47c iPhone com erro: a frase do erro inteira, as 13 teclas inteiras e sem rolar, e "Apagar", "Cancelar" e "Confirmar" inteiros', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Iphone erro');
  await balcaoNaSala(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Altura').click();
  await digitarNoTeclado(pagina, '3000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const tamanho = IPHONE_402;
  await pagina.setViewportSize(tamanho);
  await pagina.waitForTimeout(400);
  const erro = await erroDoPainel(pagina);
  confere(erro.length > 0, `47c. a altura 3000 dá erro no painel (${erro})`);
  confere(erro.includes('passa do tamanho da chapa'), `47c. o erro diz "passa do tamanho da chapa" (${erro})`);
  const caixaDoErro = await painelDaVista(pagina).locator('.painel-erro').boundingBox();
  confere(
    caixaDoErro !== null &&
      caixaDoErro.x >= 0 &&
      caixaDoErro.y >= 0 &&
      caixaDoErro.x + caixaDoErro.width <= tamanho.width &&
      caixaDoErro.y + caixaDoErro.height <= tamanho.height,
    `47c. a frase do erro inteira à vista (${JSON.stringify(caixaDoErro)})`,
  );
  await conferirTeclas47(pagina, tamanho, 'balcão com erro 402 x 714');
  await conferirBotoes47(pagina, tamanho, ['Apagar', 'Cancelar', 'Confirmar'], 'balcão com erro 402 x 714');
  await capturar(pagina, 'parede-47-erro-402.png');
}, { escala: 2 });

await bloco('47d iPhone, divisória: o teclado, "Medidas do móvel", "Tirar", "Cancelar" e "Confirmar" inteiros em 402 x 714', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Iphone divisoria');
  await balcaoComDivisoria(pagina);
  await pagina.setViewportSize(IPHONE_402);
  await pagina.waitForTimeout(400);
  await abrirVistaSeFechada(pagina);
  await tocarNaVista(pagina, ...P46_TOQUE_DIVISORIA);
  await esperarPainel(pagina);
  const rotulo = 'divisória 402 x 714';
  confere(await temTeclado(pagina), `47d. ${rotulo}: o teclado aparece`);
  await conferirTeclas47(pagina, IPHONE_402, rotulo);
  await conferirBotoes47(pagina, IPHONE_402, ['Medidas do móvel'], rotulo, { numaLinha: false });
  await conferirBotoes47(pagina, IPHONE_402, ['Tirar', 'Cancelar', 'Confirmar'], rotulo);
  await capturar(pagina, 'parede-47-divisoria-402.png');
}, { escala: 2 });

// 48 (M3b): o balcão de 3000 (mais largo que a chapa de 2750). Ver o comentário do topo.
const TOTAL_48 = '3000 mm passa da chapa (2750 × 1850 mm).';
const DIVIDIR_2_48 = 'Dividir em 2 módulos de 1500 mm?';
const DIVIDIR_3_48 = 'Dividir em 3 módulos de 1000 mm?';
const PADRAO_3_48 = 'Com 3 módulos de 1000 mm, portas e prateleiras ficam dentro do limite do padrão.';
const NESSA_LARGURA_48 = 'Nessa largura, portas e prateleiras ficam dentro do limite do padrão.';
const UNIAO_48 = 'A ferragem que une os módulos ainda não é gerada pelo programa: não entra na lista nem na furação.';
const FAIXA_48 = '2 balcões. A ferragem de união não entra na lista.';
const TELAS_48 = [IPHONE_402, { width: 375, height: 667 }, { width: 1024, height: 768 }];
// A receita exportada grava a largura em mm: 1500 são 1500 mm.
const LARGURA_1500_48 = 1500;

// A pergunta "Dividir em módulos?" está na tela (a frase "Dividir em " só existe nela).
const estaNaDivisao48 = async (pagina) => (await textoDoPainel(pagina)).includes('Dividir em ');
const MSG_COM_MODULOS_48 = 'Crie os módulos ou toque em Voltar primeiro.';

// O ponto comum às duas caixas (o centro da parte em que se cruzam), ou `null` se não se cruzam.
function pontoComum48(a, b) {
  if (!a || !b) return null;
  const x0 = Math.max(a.x, b.x);
  const x1 = Math.min(a.x + a.width, b.x + b.width);
  const y0 = Math.max(a.y, b.y);
  const y1 = Math.min(a.y + a.height, b.y + b.height);
  return x0 < x1 && y0 < y1 ? { x: (x0 + x1) / 2, y: (y0 + y1) / 2 } : null;
}

// A cota do móvel tocado de um campo (`data-cota-do-movel`) na vista: o centro do texto dela tem de estar dentro da folha
// (`svg.folha`), e o `elementFromPoint` ali tem de cair na própria cota, não num painel nem noutra cota por cima.
const cotaAVista48 = (pagina, qual) =>
  pagina.evaluate((qual) => {
    const grupo = document.querySelector(`section.vista-parede g.cotas-do-movel g.cota[data-cota-do-movel="${qual}"]`);
    const texto = grupo?.querySelector('text.cota-valor');
    const folha = document.querySelector('svg.folha');
    if (!grupo || !texto || !folha) return { ok: false, motivo: 'sem a cota ou a folha' };
    const r = texto.getBoundingClientRect();
    const f = folha.getBoundingClientRect();
    const x = r.left + r.width / 2;
    const y = r.top + r.height / 2;
    const naFolha = x >= f.left && x <= f.right && y >= f.top && y <= f.bottom;
    const el = document.elementFromPoint(x, y);
    const naCota = !!el && grupo.contains(el);
    return { ok: naFolha && naCota, x, y, naFolha, naCota };
  }, qual);

// A faixa da vista (depois de criar) por cima da miniatura da planta. A miniatura tem `pointer-events: none`, então o
// `elementFromPoint` não a devolve nunca: a conta que vale é o `z-index` calculado da faixa, maior que o da miniatura.
// O `elementFromPoint` vai junto, para mostrar o que está em cada um dos cinco pontos da primeira linha da faixa.
const faixaSobreAMiniatura48 = (pagina) =>
  pagina.evaluate(() => {
    const faixa = document.querySelector('section.vista-parede .faixas-folha');
    const miniatura = document.querySelector('section.vista-parede .miniatura-da-parede');
    if (!faixa || !miniatura) return { ok: false, motivo: 'sem a faixa ou sem a miniatura' };
    const caminho = document.createTreeWalker(faixa, NodeFilter.SHOW_TEXT);
    let no = caminho.nextNode();
    while (no && !no.textContent.trim()) no = caminho.nextNode();
    if (!no) return { ok: false, motivo: 'faixa sem texto' };
    const r = document.createRange();
    r.selectNodeContents(no);
    const linha = r.getClientRects()[0];
    if (!linha) return { ok: false, motivo: 'sem caixa para o texto' };
    const cobertos = [0.02, 0.25, 0.5, 0.75, 0.98].filter((f) => {
      const el = document.elementFromPoint(linha.left + linha.width * f, linha.top + linha.height / 2);
      return el === miniatura || miniatura.contains(el);
    }).length;
    const zFaixa = Number(getComputedStyle(faixa).zIndex);
    const zMiniatura = Number(getComputedStyle(miniatura).zIndex);
    return { ok: cobertos === 0 && zFaixa > zMiniatura, cobertos, zFaixa, zMiniatura };
  });

// O balcão com 3000 digitado na largura e "Confirmar".
async function pedirDividir48(pagina) {
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '3000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
}

// "−" e "+" (o texto é só o sinal; o nome é o aria-label): inteiros, numa linha, com 44 px ou mais, e com o próprio
// botão no centro (nada por cima).
async function conferirMaisMenos48(pagina, tamanho, rotulo) {
  const nomes = ['Menos módulos', 'Mais módulos'];
  const caixas = await Promise.all(nomes.map((nome) => botaoDoPainel(pagina, nome).boundingBox()));
  confere(
    caixas.every((c) => c !== null && c.x >= 0 && c.y >= 0 && c.x + c.width <= tamanho.width && c.y + c.height <= tamanho.height),
    `48. ${rotulo}: "−" e "+" inteiros dentro da janela (${JSON.stringify(caixas)})`,
  );
  confere(
    caixas.every((c) => c !== null && Math.abs(c.y - caixas[0].y) <= 1 && c.height >= 44),
    `48. ${rotulo}: "−" e "+" numa linha, com 44 px de altura ou mais`,
  );
  const cobertos = await pagina.evaluate((nomes) =>
    nomes.map((nome) => {
      const b = [...document.querySelectorAll('section.painel-croqui button')].find((e) => e.getAttribute('aria-label') === nome);
      if (!b) return 'sem o botão';
      const r = b.getBoundingClientRect();
      const el = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return b === el || b.contains(el) ? 'ok' : `coberto por ${el?.tagName ?? 'nada'}`;
    }),
  nomes);
  confere(cobertos.every((c) => c === 'ok'), `48. ${rotulo}: no centro de "−" e de "+" está o próprio botão (${cobertos.join(', ')})`);
}

// A pergunta à vista no tamanho: "Voltar" e "Criar 2 módulos" inteiros e numa linha; "−", a contagem e "+" também;
// o miolo sem rolar; as frases dentro da janela; sem rolagem lateral na página.
async function conferirPergunta48(pagina, tamanho, rotulo) {
  await conferirBotoes47(pagina, tamanho, ['Voltar', 'Criar 2 módulos'], `pergunta 48 ${rotulo}`);
  await conferirMaisMenos48(pagina, tamanho, rotulo);
  const medidas = await pagina.evaluate(() => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    const frases = [...document.querySelectorAll('section.painel-croqui .painel-frase, section.painel-croqui .painel-rotulo')];
    return {
      rolagem: miolo ? miolo.scrollHeight - miolo.clientHeight : -1,
      lateral: document.documentElement.scrollWidth - window.innerWidth,
      foraDaJanela: frases.filter((e) => {
        const r = e.getBoundingClientRect();
        return r.left < 0 || r.right > window.innerWidth || r.bottom > window.innerHeight;
      }).length,
    };
  });
  confere(medidas.rolagem <= 0, `48. ${rotulo}: o miolo da pergunta não rola (${medidas.rolagem} px)`);
  confere(medidas.foraDaJanela === 0, `48. ${rotulo}: as frases da pergunta estão inteiras na janela`);
  confere(medidas.lateral <= 0, `48. ${rotulo}: sem rolagem lateral na página (${medidas.lateral} px)`);
}

await bloco('48 balcão de 3000 (mais largo que a chapa): a pergunta "Dividir em módulos?", "−", "+", "Voltar", criar e desfazer; com divisória, "Criar ao lado" (M6b)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Pergunta dividir');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  confere(moveisDoProjeto(antes).length === 1, `48. a sala tem um balcão (${moveisDoProjeto(antes).length})`);

  // A pergunta: as frases, sem teclado e sem campo.
  await pedirDividir48(pagina);
  const texto = await textoDoPainel(pagina);
  confere(await estaNaDivisao48(pagina), `48. 3000 abre a pergunta "Dividir em módulos?" (${texto.slice(0, 160)})`);
  for (const frase of [TOTAL_48, DIVIDIR_2_48, PADRAO_3_48, UNIAO_48]) {
    confere(texto.includes(frase), `48. a pergunta traz "${frase}"`);
  }
  confere(!(await temTeclado(pagina)), '48. a pergunta não tem teclado');
  confere((await painelDaVista(pagina).locator('button.campo-medida').count()) === 0, '48. a pergunta não tem campo');

  // "−" desabilitado no 2; "+" leva a 3; "−" volta ao 2.
  confere(await botaoDoPainel(pagina, 'Menos módulos').isDisabled(), '48. com 2 módulos, "−" está desabilitado');
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await pagina.waitForTimeout(300);
  let depois = await textoDoPainel(pagina);
  confere(
    depois.includes(DIVIDIR_3_48) && depois.includes(NESSA_LARGURA_48) && depois.includes('Criar 3 módulos'),
    `48. "+" leva a 3 módulos (${depois.slice(0, 200)})`,
  );
  await botaoDoPainel(pagina, 'Menos módulos').click();
  await pagina.waitForTimeout(300);
  depois = await textoDoPainel(pagina);
  confere(depois.includes(DIVIDIR_2_48) && depois.includes('Criar 2 módulos'), '48. "−" volta a 2 módulos');

  // "5" e Enter (com o foco fora dos botões) e um toque no corpo do balcão não mudam nada.
  await pagina.evaluate(() => document.activeElement?.blur?.());
  await pagina.keyboard.press('5');
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(300);
  confere(await estaNaDivisao48(pagina) && (await textoDoPainel(pagina)).includes(DIVIDIR_2_48), '48. "5" e Enter não mudam a pergunta');
  await tocarNaVista(pagina, 900, 400);
  await pagina.waitForTimeout(300);
  confere(await estaNaDivisao48(pagina), '48. tocar no corpo do balcão não muda a pergunta');

  // Nos três tamanhos: à vista, inteira, com a captura.
  for (const tamanho of TELAS_48) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await conferirPergunta48(pagina, tamanho, rotulo);
    await capturar(pagina, `parede-48-pergunta-${tamanho.width}.png`);
    if (tamanho.width === 1024) {
      // As duas cotas do móvel, cada uma pelo seu atributo, à vista: tocar em cada uma não muda a pergunta.
      // A do canto por último: se o toque nela trocasse o campo por trás da pergunta, o "Largura" de depois do "Voltar"
      // não estaria ativo (a conferência do campo ativo pega a quebra do `movel_perguntando()` no toque).
      for (const [qual, rotulo] of [
        ['largura', 'da largura'],
        ['canto-esquerdo', 'do canto esquerdo'],
      ]) {
        const cota = await cotaAVista48(pagina, qual);
        confere(cota.ok, `48. a cota ${rotulo} está à vista na folha e nada cobre o centro dela (${JSON.stringify(cota)})`);
        if (!cota.ok) continue;
        await tocarPx(pagina, cota.x, cota.y);
        await pagina.waitForTimeout(300);
        confere(
          (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes(TOTAL_48),
          `48. tocar na cota ${rotulo} não muda a pergunta`,
        );
      }
    }
  }

  // "Voltar" devolve o painel com 3000; "Confirmar" pergunta de novo; Esc também volta ao painel com 3000.
  await pagina.setViewportSize(IPHONE_402);
  await pagina.waitForTimeout(400);
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(300);
  confere(
    !(await estaNaDivisao48(pagina)) && (await numeroDoCampo(pagina, 'Largura')) === 3000,
    `48. "Voltar" devolve o painel com 3000 (${await valorDoCampo(pagina, 'Largura')})`,
  );
  // Os toques nas cotas, com a pergunta na tela, não trocaram o campo ativo por trás dela.
  confere(
    (await campoAtivo(pagina)).includes('Largura'),
    `48. depois de "Voltar", o campo ativo continua "Largura" (${await campoAtivo(pagina)})`,
  );
  // Até 500 ms depois de "Voltar", o painel que voltou não age (`voltou_agora`): espera 600 ms antes de "Confirmar".
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaDivisao48(pagina), '48. "Confirmar" pergunta de novo');
  // Com a pergunta na tela, "Salvar alterações" e "Móvel" dizem a frase de recusa; a pergunta continua.
  await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(MSG_COM_MODULOS_48) && (await estaNaDivisao48(pagina)),
    `48. com a pergunta na tela, "Salvar alterações" diz "${MSG_COM_MODULOS_48}" (${(await textoDoPainel(pagina)).slice(0, 160)})`,
  );
  // No celular em pé o painel cobre a barra de baixo, onde fica o "Móvel": este toque é com ele deitado.
  await pagina.setViewportSize({ width: 874, height: 402 });
  await pagina.waitForTimeout(400);
  await pagina.locator('section.vista-parede button').filter({ hasText: /^Móvel$/ }).first().click();
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(MSG_COM_MODULOS_48) && (await estaNaDivisao48(pagina)),
    '48. com a pergunta na tela, "Móvel" diz a mesma frase, e a pergunta continua',
  );
  await pagina.setViewportSize(IPHONE_402);
  await pagina.waitForTimeout(400);
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  confere(
    !(await estaNaDivisao48(pagina)) && (await painelDaVista(pagina).count()) === 1 && (await numeroDoCampo(pagina, 'Largura')) === 3000,
    '48. Esc tira a pergunta e o painel volta com 3000',
  );
  // O painel que acabou de voltar não age por 500 ms (`voltou_agora`): espera 600 ms antes do próximo toque.
  await pagina.waitForTimeout(600);

  // Toque duplo em "Confirmar": o segundo toque tem de cair em "Criar 2 módulos", senão nada se prova. Medem-se as duas
  // caixas (a pergunta uma vez; "Voltar"; 600 ms; "Confirmar") e o toque duplo vai ao ponto comum às duas. A pergunta
  // fica, e o projeto continua com um balcão.
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const criarCaixa = await botaoDoPainel(pagina, 'Criar 2 módulos').boundingBox();
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);
  const confirmarCaixa = await botaoDoPainel(pagina, 'Confirmar').boundingBox();
  const ponto = pontoComum48(criarCaixa, confirmarCaixa) ?? { x: 0, y: 0 };
  confere(
    pontoComum48(criarCaixa, confirmarCaixa) !== null,
    `48. "Confirmar" e "Criar 2 módulos" têm um ponto comum (${JSON.stringify([criarCaixa, confirmarCaixa])})`,
  );
  await pagina.mouse.click(ponto.x, ponto.y);
  await pagina.mouse.click(ponto.x, ponto.y);
  await pagina.waitForTimeout(300);
  confere(await estaNaDivisao48(pagina), '48. o toque duplo em "Confirmar" deixa a pergunta na tela');
  // A pergunta "Dividir" está na tela: "Voltar" (o painel volta com 3000), 600 ms e "Cancelar" tiram o número antes de
  // exportar (a Planta recusa com medida digitada). `pedirDividir48` reabre a pergunta logo abaixo.
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '48. o toque duplo não muda o projeto (continua com um balcão)');

  // "Criar 2 módulos", depois de 600 ms: o painel fecha, a faixa diz a frase, e há dois balcões de 1500 mm.
  await pedirDividir48(pagina);
  confere(await estaNaDivisao48(pagina), '48. a pergunta abre de novo para criar');
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Criar 2 módulos').click();
  confere(await painelSumiu(pagina), '48. "Criar 2 módulos" fecha o painel');
  const faixa = await textoDaFaixa(pagina);
  confere(faixa.includes(FAIXA_48), `48. a faixa diz "${FAIXA_48}" (${faixa})`);
  const criado = await exportarProjeto(pagina);
  const dois = moveisDoProjeto(criado);
  confere(dois.length === 2, `48. o projeto tem dois balcões (${dois.length})`);
  const xs = dois.map((m) => m.posicao?.translacao?.[0]).sort((a, b) => a - b);
  confere(xs.length === 2 && xs[1] - xs[0] === 1500, `48. os dois balcões ficam a 1500 mm um do outro (${xs})`);
  const larguras = dois.map((m) => m.receita?.trechos?.[0]?.caixa?.largura);
  confere(
    larguras.every((l) => l === LARGURA_1500_48),
    `48. cada balcão tem 1500 mm na receita (${JSON.stringify(larguras)})`,
  );
  for (const tamanho of [IPHONE_402, { width: 375, height: 667 }]) {
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    const faixaLivre = await faixaSobreAMiniatura48(pagina);
    confere(faixaLivre.ok, `48. ${tamanho.width} x ${tamanho.height}: a faixa dos módulos está por cima da miniatura (${JSON.stringify(faixaLivre)})`);
  }
  await pagina.setViewportSize(IPHONE_402);
  await pagina.waitForTimeout(400);
  await capturar(pagina, 'parede-48-criados-402.png');

  // A vista mostra os dois balcões: o meio de cada um abre "Balcão" com 1500 de largura e o seu canto esquerdo.
  for (const [x, canto] of [[1250, 500], [2750, 2000]]) {
    await tocarNaVista(pagina, x, 400);
    await esperarPainel(pagina);
    confere(
      (await tituloDoPainel(pagina)).includes('Balcão') && (await numeroDoCampo(pagina, 'Largura')) === LARGURA_1500_48 &&
        (await numeroDoCampo(pagina, 'Do canto esquerdo')) === canto,
      `48. o meio do balcão em ${x} mm abre "Balcão" com 1500 e canto ${canto} (${await tituloDoPainel(pagina)})`,
    );
  }

  // Um "Desfazer" na vista devolve o projeto igual ao de antes (o Esc tira o painel do balcão tocado, que a cobre).
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '48. "Desfazer" devolve o projeto igual ao de antes');

  // Dois cliques seguidos em "Voltar" (o segundo cai no "Apagar" do rodapé normal) nos quatro tamanhos: o painel continua
  // aberto com 3000 e o projeto é o de antes. (Exportar fecha o painel: o 3000 é conferido antes.)
  for (const tamanho of [IPHONE_402, { width: 375, height: 667 }, { width: 1024, height: 768 }, { width: 820, height: 1180 }]) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await pedirDividir48(pagina);
    confere(await estaNaDivisao48(pagina), `48. toque duplo em "Voltar" (${rotulo}): a pergunta abre`);
    const voltar = await botaoDoPainel(pagina, 'Voltar').boundingBox();
    const vx = voltar.x + voltar.width / 2;
    const vy = voltar.y + voltar.height / 2;
    await pagina.mouse.click(vx, vy);
    await pagina.mouse.click(vx, vy);
    await pagina.waitForTimeout(300);
    confere(
      !(await estaNaDivisao48(pagina)) && (await painelDaVista(pagina).count()) === 1 && (await numeroDoCampo(pagina, 'Largura')) === 3000,
      `48. toque duplo em "Voltar" (${rotulo}): o painel continua aberto com 3000 (${(await textoDoPainel(pagina)).slice(0, 120)})`,
    );
    // Com 3000 digitado no painel, "Cancelar" antes de exportar (a Planta recusa com medida digitada). O painel que
    // acabou de voltar não age por 500 ms (`voltou_agora`): espera antes.
    await pagina.waitForTimeout(600);
    await botaoDoPainel(pagina, 'Cancelar').click();
    await pagina.waitForTimeout(300);
    confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), `48. toque duplo em "Voltar" (${rotulo}): o projeto é o de antes`);
  }

  // Com uma divisória no balcão (de 800 mm), 3000 pergunta "Criar ao lado" (M6b): a diferença de 2200 mm vira 1 módulo
  // vazio ao lado, e o balcão fica como está. O bloco 50 confere o resto (o "+", a receita, o erro abaixo de 300 mm).
  const comDivisoria = await paginaNova(contexto, erros);
  await novoProjeto(comDivisoria, 'Pergunta com divisoria');
  await balcaoComDivisoria(comDivisoria);
  await tocarNaVista(comDivisoria, 600, 400);
  await esperarPainel(comDivisoria);
  await campoDoPainel(comDivisoria, 'Largura').click();
  await digitarNoTeclado(comDivisoria, '3000');
  await botaoDoPainel(comDivisoria, 'Confirmar').click();
  await comDivisoria.waitForTimeout(300);
  confere(
    (await textoDoPainel(comDivisoria)).includes('Criar ao lado 1 módulo vazio de 2200 mm?') && (await erroDoPainel(comDivisoria)) === '',
    `48. com divisória, 3000 pergunta "Criar ao lado 1 módulo vazio de 2200 mm?", sem erro (${(await textoDoPainel(comDivisoria)).slice(0, 200)})`,
  );

  // Com "Móvel" ligado e a pergunta na tela (1024 x 768): um risco reto na parede, fora do balcão, é recusado com a frase
  // da pergunta, e não com a da medida digitada; a pergunta continua e o projeto não muda. Com a pergunta na tela, o
  // projeto é conferido depois de "Voltar" (600 ms) e "Cancelar", que tiram o número (a Planta recusa com medida digitada).
  const comRisco = await paginaNova(contexto, erros);
  await comRisco.setViewportSize({ width: 1024, height: 768 });
  await novoProjeto(comRisco, 'Risco com a pergunta');
  await balcaoNaSala(comRisco);
  const antesDoRisco = await exportarProjeto(comRisco);
  await ligarDesenho(comRisco);
  await tocarNoBalcao(comRisco);
  confere(
    (await tituloDoPainel(comRisco)).includes('Balcão'),
    `48. com "Móvel" ligado, tocar no balcão abre o painel "Balcão" (${await tituloDoPainel(comRisco)})`,
  );
  await campoDoPainel(comRisco, 'Largura').click();
  await digitarNoTeclado(comRisco, '3000');
  await botaoDoPainel(comRisco, 'Confirmar').click();
  await comRisco.waitForTimeout(300);
  confere(await estaNaDivisao48(comRisco), '48. com "Móvel" ligado, "Confirmar" com 3000 põe a pergunta');
  // Um risco reto na parede, de 1000 a 2000 mm, a 1200 mm de altura: acima do balcão, fora de qualquer móvel.
  await riscarNaVista(comRisco, [[1000, 1200], [2000, 1200]], { tipo: 'pen' });
  await comRisco.waitForTimeout(300);
  const textoDoRisco = await textoDoPainel(comRisco);
  confere(
    textoDoRisco.includes(MSG_COM_MODULOS_48) && !textoDoRisco.includes('Confirme ou cancele a medida primeiro.'),
    `48. o risco recusado diz "${MSG_COM_MODULOS_48}" (${textoDoRisco.slice(0, 160)})`,
  );
  confere(await estaNaDivisao48(comRisco), '48. a pergunta continua depois do risco recusado');
  await botaoDoPainel(comRisco, 'Voltar').click();
  await comRisco.waitForTimeout(600);
  await botaoDoPainel(comRisco, 'Cancelar').click();
  await comRisco.waitForTimeout(300);
  // "Móvel" ligado: o desenho desliga antes da conferência do projeto, que é feita pela Planta.
  if (await desenhoLigado(comRisco)) await desligarDesenho(comRisco);
  confere(isDeepStrictEqual(antesDoRisco, await exportarProjeto(comRisco)), '48. o risco recusado não muda o projeto');
}, { escala: 2 });

await bloco('48b criar com outro número e outra medida: 3000 por 800, "+" e "Criar 3 módulos": três balcões de 1000 mm, de altura 800, e "Desfazer" devolve o projeto', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tres modulos');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '3000');
  await campoDoPainel(pagina, 'Altura').click();
  await digitarNoTeclado(pagina, '800');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaDivisao48(pagina), '48b. 3000 de largura e 800 de altura abrem a pergunta');
  // "Criar" logo depois do "+" (menos de 500 ms, com o relógio da página parado) não age: seria o segundo toque de um
  // toque duplo. Passado esse tempo, cria.
  await pagina.waitForTimeout(600);
  await fixarRelogio(pagina);
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await botaoDoPainel(pagina, 'Criar 3 módulos').click();
  await pagina.waitForTimeout(300);
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 3 módulos'),
    '48b. "+" leva a "Criar 3 módulos", e "Criar" logo depois do "+" não age',
  );
  await soltarRelogio(pagina);
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Criar 3 módulos').click();
  await pagina.waitForTimeout(300);
  confere(await painelSumiu(pagina), '48b. "Criar 3 módulos" fecha o painel');
  const faixa = await textoDaFaixa(pagina);
  confere(faixa.includes('3 balcões. A ferragem de união não entra na lista.'), `48b. a faixa diz "3 balcões..." (${faixa})`);
  const criado = await exportarProjeto(pagina);
  const tres = moveisDoProjeto(criado);
  confere(tres.length === 3, `48b. o projeto tem três balcões (${tres.length})`);
  const xs = tres.map((m) => m.posicao?.translacao?.[0]).sort((a, b) => a - b);
  confere(xs.length === 3 && xs[1] - xs[0] === 1000 && xs[2] - xs[1] === 1000, `48b. os três ficam a 1000 mm um do outro (${xs})`);
  const larguras = tres.map((m) => m.receita?.trechos?.[0]?.caixa?.largura);
  confere(larguras.every((l) => l === 1000), `48b. cada balcão tem 1000 mm na receita (${JSON.stringify(larguras)})`);
  // A altura de cada um, pelo painel: tocar no meio e ler "Altura" 800.
  for (const x of [1000, 2000, 3000]) {
    await tocarNaVista(pagina, x, 400);
    await esperarPainel(pagina);
    confere((await numeroDoCampo(pagina, 'Altura')) === 800, `48b. o balcão do meio em ${x} mm tem altura 800 (${await valorDoCampo(pagina, 'Altura')})`);
  }
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '48b. "Desfazer" devolve o projeto igual ao de antes');
}, { escala: 2 });

await bloco('48c recusa do canto na tela: balcão a 500 na parede de 4001, largura 3600: erro com "do canto direito", sem pergunta, com 3600 no campo e o projeto igual', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Recusa do canto');
  await balcaoNaSala(pagina);
  const antes = await exportarProjeto(pagina);
  await tocarNoBalcao(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '3600');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const erro = await erroDoPainel(pagina);
  confere(erro.includes('do canto direito'), `48c. o erro diz "do canto direito" (${erro})`);
  confere(!(await estaNaDivisao48(pagina)), '48c. sem pergunta');
  confere((await numeroDoCampo(pagina, 'Largura')) === 3600, '48c. o campo tem 3600');
  // Com 3600 digitado e o erro no painel, "Cancelar" antes de exportar (a Planta recusa com medida digitada).
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '48c. o projeto é o de antes');
}, { escala: 2 });

// Os botões da pergunta de fechar a aba (`.confirmar-fechar`): três, inteiros na janela, e cada um com ele mesmo no centro.
async function conferirPergunta47h(pagina, tamanho, rotulo) {
  const botoes = await pagina.evaluate(() =>
    [...document.querySelectorAll('.confirmar-fechar button')].map((b) => {
      const r = b.getBoundingClientRect();
      const no = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return {
        texto: b.textContent.trim(),
        x: r.left,
        y: r.top,
        largura: r.width,
        altura: r.height,
        coberto: no === null ? 'fora da tela' : no === b || b.contains(no) ? 'ok' : `coberto por ${no.tagName}.${no.className}`,
      };
    }),
  );
  confere(botoes.length === 3, `47h. ${rotulo}: a pergunta tem três botões (${botoes.map((b) => b.texto).join(' | ') || 'nenhum'})`);
  const fora = botoes.filter((b) => !(b.x >= 0 && b.y >= 0 && b.x + b.largura <= tamanho.width && b.y + b.altura <= tamanho.height));
  confere(
    botoes.length > 0 && fora.length === 0,
    `47h. ${rotulo}: os botões da pergunta inteiros na janela (fora: ${fora.map((b) => b.texto).join(' | ') || 'nenhum'})`,
  );
  const cobertos = botoes.filter((b) => b.coberto !== 'ok');
  confere(
    botoes.length > 0 && cobertos.length === 0,
    `47h. ${rotulo}: no centro de cada botão da pergunta está o próprio botão (${cobertos.map((b) => `"${b.texto}": ${b.coberto}`).join(' | ') || 'nenhum'})`,
  );
}

// O "×" da aba com alteração não salva, com um campo ativo no balcão (e, com `comErro`, a altura 3000 e "Confirmar" antes).
// Com medida digitada, o "×" é recusado: a frase vai para o painel e o número fica (a). Sem número, o painel é cancelado,
// o balcão abre de novo e o "×" abre a pergunta por cima do painel (b, c). "Cancelar" da pergunta, com um toque de
// verdade no centro dele, a tira e o painel continua com o valor do balcão.
async function fecharAbaComPainel47h(contexto, erros, nome, { comErro }) {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, nome);
  await balcaoNaSala(pagina);
  await tocarNoBalcao(pagina);
  const campo = comErro ? 'Altura' : 'Largura';
  await campoDoPainel(pagina, campo).click();
  await digitarNoTeclado(pagina, comErro ? '3000' : '900');
  if (comErro) {
    await botaoDoPainel(pagina, 'Confirmar').click();
    await pagina.waitForTimeout(300);
  }
  await pagina.setViewportSize(IPHONE_402);
  await pagina.waitForTimeout(400);
  const rotulo = `balcão 402 x 714, ${comErro ? 'com erro (altura 3000)' : 'com um campo ativo (900)'}`;
  const valorDigitado = await valorDoCampo(pagina, campo);
  const erroAntes = await erroDoPainel(pagina);
  confere(
    comErro ? erroAntes.length > 0 : erroAntes === '',
    `47h. ${rotulo}: ${comErro ? 'a frase do erro no painel' : 'sem frase de erro'} (${erroAntes})`,
  );
  if (comErro) {
    confere(erroAntes.includes('passa do tamanho da chapa'), `47h. ${rotulo}: o erro diz "passa do tamanho da chapa" (${erroAntes})`);
  }

  // O "×" da aba: no celular, ele fica na lista dos abertos, que abre pelo nome do projeto no cabeçalho.
  const fecharAba = async () => {
    if ((await pagina.locator('header.barra-celular').count()) > 0) {
      await pagina.locator('button.nome-do-projeto').click();
      await pagina.waitForSelector('section.lista-de-abertos', { state: 'visible', timeout: 20_000 });
    }
    await pagina.getByRole('button', { name: `Fechar ${nome}`, exact: true }).click();
    await pagina.waitForTimeout(300);
  };

  // (a) Com medida digitada, o "×" é recusado: a pergunta não aparece, a frase vai para o painel e o número fica.
  await fecharAba();
  confere(
    (await pagina.locator('.confirmar-fechar').count()) === 0,
    `47h. ${rotulo}: com medida digitada, o "×" não abre a pergunta de fechar`,
  );
  confere(
    (await textoDoPainel(pagina)).includes('Confirme ou cancele a medida primeiro.'),
    `47h. ${rotulo}: o "×" recusado põe "Confirme ou cancele a medida primeiro." no painel`,
  );
  confere(
    (await valorDoCampo(pagina, campo)) === valorDigitado,
    `47h. ${rotulo}: o "×" recusado mantém o campo "${campo}" com "${valorDigitado}"`,
  );
  if (comErro) {
    const erroDepois = await erroDoPainel(pagina);
    confere(erroDepois === erroAntes, `47h. ${rotulo}: a frase do erro continua no painel depois do "×" recusado (${erroDepois})`);
  }

  // (b) Sem número digitado: "Cancelar" do painel e o balcão de novo; no caso sem erro, toca no campo sem digitar.
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(400);
  await tocarNoBalcao(pagina);
  if (!comErro) await campoDoPainel(pagina, campo).click();
  await pagina.waitForTimeout(300);
  confere((await painelDaVista(pagina).count()) === 1, `47h. ${rotulo}: o painel reabre sem medida digitada`);
  const valorAntes = await valorDoCampo(pagina, campo);

  // (c) Sem medida digitada, o "×" abre a pergunta por cima do painel.
  await fecharAba();
  confere(
    (await pagina.locator('.confirmar-fechar').count()) === 1,
    `47h. ${rotulo}: sem medida digitada, o "×" da aba abre a pergunta de fechar`,
  );
  await conferirPergunta47h(pagina, IPHONE_402, rotulo);
  if (!comErro) await capturar(pagina, 'parede-47h-fechar-402.png');

  const cancelar = await pagina.locator('.confirmar-fechar button', { hasText: /^Cancelar$/ }).boundingBox();
  confere(cancelar !== null, `47h. ${rotulo}: a pergunta tem "Cancelar"`);
  if (cancelar !== null) await pagina.mouse.click(cancelar.x + cancelar.width / 2, cancelar.y + cancelar.height / 2);
  await pagina.waitForTimeout(400);
  confere((await pagina.locator('.confirmar-fechar').count()) === 0, `47h. ${rotulo}: "Cancelar" da pergunta a tira`);
  const painelFicou = (await painelDaVista(pagina).count()) === 1;
  confere(painelFicou, `47h. ${rotulo}: o painel continua aberto depois de "Cancelar" da pergunta`);
  if (painelFicou) {
    confere(
      (await valorDoCampo(pagina, campo)) === valorAntes,
      `47h. ${rotulo}: o campo "${campo}" continua com "${valorAntes}"`,
    );
  }
}

await bloco('47h iPhone, balcão: com medida digitada, o "×" da aba é recusado (a frase no painel, o número no campo); sem ela, a pergunta abre por cima do painel, com os três botões inteiros e tocáveis (402 x 714)', async (contexto, erros) => {
  await fecharAbaComPainel47h(contexto, erros, 'Iphone-fechar', { comErro: false });
}, { escala: 2 });

await bloco('47h iPhone, balcão com erro: com a altura 3000 confirmada, o "×" é recusado com a frase do erro antes; sem medida, a pergunta abre por cima do painel com os três botões inteiros (402 x 714)', async (contexto, erros) => {
  await fecharAbaComPainel47h(contexto, erros, 'Iphone-fechar-erro', { comErro: true });
}, { escala: 2 });

// A caixa da folha (a `svg.folha` da tela aberta) e a do painel de medida, em px da janela.
const caixaDaFolha = (pagina) =>
  pagina.evaluate(() => {
    const r = document.querySelector('svg.folha')?.getBoundingClientRect();
    return r ? { largura: r.width, altura: r.height, topo: r.top } : null;
  });
const caixaDoPainel = (pagina) =>
  pagina.evaluate(() => {
    const r = document.querySelector('section.painel-croqui')?.getBoundingClientRect();
    return r ? { topo: r.top, base: r.bottom, esquerda: r.left, direita: r.right, largura: r.width, altura: r.height } : null;
  });

await bloco('47e iPhone: a folha tem o mesmo tamanho antes do toque no móvel e com o painel aberto, em 402 x 714 e 440 x 956', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Iphone folha');
  await balcaoNaSala(pagina);
  for (const tamanho of [IPHONE_402, { width: 440, height: 956 }]) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    const antes = await caixaDaFolha(pagina);
    await tocarNoBalcao(pagina);
    const com = await caixaDaFolha(pagina);
    confere(antes !== null && com !== null, `47e. ${rotulo}: a folha e o painel de medida na tela`);
    if (antes !== null && com !== null) {
      confere(
        Math.abs(antes.largura - com.largura) <= 0.5 && Math.abs(antes.altura - com.altura) <= 0.5,
        `47e. ${rotulo}: a folha com o mesmo tamanho antes do toque (${antes.largura} x ${antes.altura}) e com o painel aberto (${com.largura} x ${com.altura})`,
      );
    }
    await botaoDoPainel(pagina, 'Cancelar').click();
    await painelSumiu(pagina);
  }
}, { escala: 2 });

await bloco('47f iPhone, painel aberto: rolada até o fim, o painel fica no lugar e sobra desenho acima dele; "Cancelar" fecha, e "Voltar para a planta" e o rodapé ficam livres', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Iphone rolagem');
  await balcaoNaSala(pagina);
  await pagina.setViewportSize(IPHONE_402);
  await pagina.waitForTimeout(400);
  const alturaSemPainel = await pagina.evaluate(() => document.documentElement.scrollHeight);
  await tocarNoBalcao(pagina);
  const rotulo = 'balcão 402 x 714, com o painel aberto';
  const painelAntes = await caixaDoPainel(pagina);
  await pagina.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await pagina.waitForTimeout(300);
  const painelDepois = await caixaDoPainel(pagina);
  const folha = await caixaDaFolha(pagina);
  confere(
    painelAntes !== null && painelDepois !== null && Math.abs(painelAntes.topo - painelDepois.topo) <= 1 && Math.abs(painelAntes.base - painelDepois.base) <= 1,
    `47f. ${rotulo}: o painel não sai do lugar ao rolar (${JSON.stringify(painelAntes)} e ${JSON.stringify(painelDepois)})`,
  );
  confere(folha !== null && folha.topo <= 60, `47f. ${rotulo}: a borda de cima da folha a 60 px ou menos do alto da janela (${folha?.topo})`);
  await capturar(pagina, 'parede-47-rolado-402.png');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await painelSumiu(pagina);
  const alturaDepoisDoCancelar = await pagina.evaluate(() => document.documentElement.scrollHeight);
  confere(
    alturaDepoisDoCancelar === alturaSemPainel,
    `47f. ${rotulo}: depois de "Cancelar", a altura da página volta a ${alturaSemPainel} px (está em ${alturaDepoisDoCancelar})`,
  );
  await pagina.evaluate(() => window.scrollTo(0, 0));
  await pagina.waitForTimeout(300);
  const alcance = await pagina.evaluate(() => {
    const topo = (el) => {
      const r = el.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      const no = document.elementFromPoint(cx, cy);
      const caixa = { x: r.x, y: r.y, width: r.width, height: r.height };
      return { caixa, coberto: no === null ? 'fora da tela' : el === no || el.contains(no) ? 'ok' : `coberto por ${no.tagName}.${no.className}` };
    };
    const voltar = [...document.querySelectorAll('section.vista-parede button, header.barra-celular button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent.trim()) === 'Voltar para a planta');
    const rodape = document.querySelector('footer.rodape');
    return {
      voltar: voltar ? topo(voltar) : null,
      rodape: rodape ? topo(rodape) : null,
      janela: { largura: innerWidth, altura: innerHeight },
    };
  });
  const dentro = (r) => r && r.caixa.y >= 0 && r.caixa.y + r.caixa.height <= IPHONE_402.height && r.caixa.x >= 0 && r.caixa.x + r.caixa.width <= IPHONE_402.width;
  confere(dentro(alcance.voltar) && alcance.voltar.coberto === 'ok', `47f. ${rotulo}: "Voltar para a planta" alcançável ao rolar para o alto (${JSON.stringify(alcance.voltar)})`);
  confere(alcance.rodape !== null && alcance.rodape.coberto === 'ok', `47f. ${rotulo}: nada por cima do rodapé do app depois de "Cancelar" (${alcance.rodape?.coberto})`);
}, { escala: 2 });

await bloco('47g iPhone, planta: o painel de medida da porta fica inteiro na janela, com as teclas (402 x 714)', async (contexto, erros) => {
  const planta = await paginaNova(contexto, erros);
  await novoProjeto(planta, 'Iphone planta');
  await salaComAbertura(planta, 'Porta', -1519);
  await botaoDaVista(planta, 'Voltar para a planta').click();
  await planta.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 });
  await tocarMm(planta, -1519, -1500);
  await esperarPainel(planta);
  await planta.setViewportSize(IPHONE_402);
  await planta.waitForTimeout(400);
  const rotulo = 'planta, porta 402 x 714';
  if (!(await temTeclado(planta))) {
    await campoDoPainel(planta, 'Do canto esquerdo').click();
    await planta.waitForTimeout(300);
  }
  confere(await temTeclado(planta), `47g. ${rotulo}: o teclado aparece`);
  const caixa = await caixaDoPainel(planta);
  confere(
    caixa !== null && caixa.topo >= 0 && caixa.base <= IPHONE_402.height && caixa.esquerda >= 0 && caixa.direita <= IPHONE_402.width,
    `47g. ${rotulo}: o painel inteiro na janela (${JSON.stringify(caixa)})`,
  );
  await conferirTeclas47(planta, IPHONE_402, rotulo);
  await conferirBotoes47(planta, IPHONE_402, ['Apagar porta', 'Fechar', 'Aplicar'], rotulo);
}, { escala: 2 });

// O painel "Corrigir medida" da cota de parede (a de 400 mm, com a caixa "Travar esta medida"): inteiro na janela, com
// as teclas, a caixa, "Cancelar" e "Aplicar", em 402 x 714 e em 375 x 667.
await bloco('47i iPhone, planta: o painel "Corrigir medida" da cota de parede inteiro na janela, com as teclas, "Travar esta medida", "Cancelar" e "Aplicar" (402 x 714 e 375 x 667)', async (contexto, erros) => {
  const planta = await paginaNova(contexto, erros);
  await novoProjeto(planta, 'Iphone corrigir');
  await salaComDivisoria(planta, { divisoria: false });
  let caixa = null;
  for (const texto of await planta.locator('g.cotas g.cota text.cota-valor').filter({ hasText: /^(399\d|400\d)$/ }).all()) {
    const b = await texto.boundingBox();
    if (b && (!caixa || b.y > caixa.y)) caixa = b;
  }
  confere(caixa !== null, '47i. a cota da parede de baixo (399x ou 400x mm) está na planta');
  if (caixa === null) return;
  await tocarPx(planta, caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await planta.waitForSelector('section[aria-label="Corrigir medida"]', { timeout: 5_000 });
  confere(
    (await painelDaVista(planta).locator('label.painel-check').count()) === 1,
    '47i. o "Corrigir medida" da cota de parede tem a caixa "Travar esta medida"',
  );
  for (const tamanho of TELAS_IPHONE) {
    const rotulo = `corrigir medida ${tamanho.width} x ${tamanho.height}`;
    await planta.setViewportSize(tamanho);
    await planta.waitForTimeout(400);
    confere(await temTeclado(planta), `47i. ${rotulo}: o teclado aparece`);
    await conferirTeclas47(planta, tamanho, rotulo);
    await conferirBotoes47(planta, tamanho, ['Cancelar', 'Aplicar'], rotulo);
    const caixaPainel = await caixaDoPainel(planta);
    confere(
      caixaPainel !== null && caixaPainel.topo >= 0 && caixaPainel.base <= tamanho.height && caixaPainel.esquerda >= 0 && caixaPainel.direita <= tamanho.width,
      `47i. ${rotulo}: o painel inteiro na janela (${JSON.stringify(caixaPainel)})`,
    );
    const travar =await painelDaVista(planta).locator('label.painel-check').boundingBox();
    confere(
      travar !== null && travar.x >= 0 && travar.y >= 0 && travar.x + travar.width <= tamanho.width && travar.y + travar.height <= tamanho.height,
      `47i. ${rotulo}: "Travar esta medida" inteira na janela (${JSON.stringify(travar)})`,
    );
    if (tamanho.width === 375) await capturar(planta, 'parede-47i-corrigir-375.png');
  }
}, { escala: 2 });

// M5: o traço de 500 a 3500 (3000 mm, mais largo que a chapa) pergunta "Dividir em 2 módulos de 1500 mm?" no "Móvel novo",
// com a prévia repartida, e "Criar 2 módulos" cria os dois com um toque.
const DIVIDIR_2_49 = 'Dividir em 2 módulos de 1500 mm?';
const DIVIDIR_3_49 = 'Dividir em 3 módulos de 1000 mm?';
const CRIAR_2_49 = 'Criar 2 módulos';
const AVISO_AMBIENTE_49 = 'Os móveis ficaram no ambiente da parede, que não é o deste cômodo.';
// Os contornos com o mesmo meio-pixel de folga de `CONTORNO_BALCAO_EXATO`: 500 a 3500 mm, de 0 a 870 mm, e de 0 a 3000 mm.
const CONTORNO_3000_EXATO = [[503.4, 42], [3503.4, 42], [3503.4, 866.6], [503.4, 866.6], [503.4, 42]];
const CONTORNO_ALTO_3000_EXATO = [[503.4, 42], [3503.4, 42], [3503.4, 2996.6], [503.4, 2996.6], [503.4, 42]];

// As divisas da prévia (`line.divisa-de-modulo`), em px da página, da esquerda para a direita.
async function divisasNaTela(pagina) {
  const linhas = await pagina.$$eval('svg.vista-da-parede line.divisa-de-modulo', (els) =>
    els.map((l) => {
      const r = l.getBoundingClientRect();
      return { x: r.left + r.width / 2, alto: r.top, baixo: r.bottom };
    }),
  );
  return linhas.sort((a, b) => a.x - b.x);
}

// A pergunta "Dividir em módulos?" do "Móvel novo" cabe no miolo (a frase e a primeira linha da grade à vista) e a
// linha de passo, "Cancelar" e "Criar 2 módulos" cabem na janela, numa linha só. O miolo pode rolar.
async function conferirPergunta49(pagina, tamanho, rotulo) {
  await conferirBotoes47(pagina, tamanho, ['Cancelar', CRIAR_2_49], `pergunta 49 ${rotulo}`);
  await conferirMaisMenos48(pagina, tamanho, rotulo);
  const medidas = await pagina.evaluate(() => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    const m = miolo ? miolo.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };
    const visivel = (e) => {
      if (!e) return false;
      const r = e.getBoundingClientRect();
      return r.top >= m.top - 1 && r.bottom <= m.bottom + 1 && r.left >= 0 && r.right <= window.innerWidth;
    };
    const pergunta = [...document.querySelectorAll('section.painel-croqui .painel-frase strong')].find((e) =>
      e.textContent.startsWith('Dividir em '),
    );
    return {
      pergunta: visivel(pergunta),
      primeiraDaGrade: visivel(document.querySelector('section.painel-croqui .grade-de-tipos button')),
      lateral: document.documentElement.scrollWidth - window.innerWidth,
    };
  });
  const titulo = await painelDaVista(pagina).locator('.painel-titulo').boundingBox();
  confere(
    titulo !== null && titulo.x >= 0 && titulo.x + titulo.width <= tamanho.width && titulo.y >= 0 && titulo.y + titulo.height <= tamanho.height,
    `49. ${rotulo}: o título do painel está inteiro na janela (${JSON.stringify(titulo)})`,
  );
  confere(medidas.pergunta, `49. ${rotulo}: a frase da pergunta está à vista no miolo`);
  confere(medidas.primeiraDaGrade, `49. ${rotulo}: a primeira linha da grade de tipos está à vista`);
  confere(medidas.lateral <= 0, `49. ${rotulo}: sem rolagem lateral na página (${medidas.lateral} px)`);
}

// "Criar" cedo sem contar com a pressa da máquina: armado antes do risco, um observador da página clica no botão assim
// que ele aparece (no mesmo quadro em que a pergunta abre, bem dentro dos 500 ms). `criarCedoFoi` diz se o clique saiu.
async function armarCriarCedo(pagina, rotulo) {
  await pagina.evaluate((nome) => {
    window.__criarCedo = false;
    const observador = new MutationObserver(() => {
      const botao = [...document.querySelectorAll('section.painel-croqui button')].find(
        (b) => b.textContent.trim() === nome,
      );
      if (botao && !window.__criarCedo) {
        window.__criarCedo = true;
        botao.click();
        observador.disconnect();
      }
    });
    observador.observe(document.body, { childList: true, subtree: true });
  }, rotulo);
}
const criarCedoFoi = (pagina) => pagina.evaluate(() => window.__criarCedo === true);

await bloco('49 traço de 3000 (mais largo que a chapa): o "Móvel novo" pergunta "Dividir em 2 módulos de 1500 mm?", com a prévia repartida; "Criar 2 módulos" cria os dois; "Cancelar" e a altura não gravam', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dividir contorno 3000');
  await abrirSalaDeBaixo(pagina, { travada: true });
  // Exportar troca de aba, e a vista que sai desarma o desenho (`on_cleanup`): o projeto se lê antes de ligá-lo.
  const antes = await exportarProjeto(pagina);
  await ligarDesenho(pagina);

  // Criar logo depois de a pergunta abrir (menos de 500 ms) não cria nada: a pergunta segue na tela, e a faixa não diz
  // que ela criou (criar fecha o painel).
  // O clique é da própria página, no quadro em que o botão aparece (não depende da pressa da máquina): armado antes do risco.
  await armarCriarCedo(pagina, CRIAR_2_49);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await pagina.waitForTimeout(600);
  confere(await criarCedoFoi(pagina), '49. o botão "Criar 2 módulos" apareceu e foi tocado logo ao abrir a pergunta');
  confere(
    (await estaNaDivisao48(pagina)) && !(await textoDaFaixa(pagina)).includes('A ferragem de união'),
    '49. "Criar 2 módulos" cedo, logo depois de a pergunta abrir, não cria nada',
  );
  await esperarPainel(pagina);

  // A pergunta: as frases, sem erro, sem teclado; a prévia não sai recusada, com uma divisa no meio (2000 mm).
  confere((await tituloDoPainel(pagina)).includes('Móvel novo'), '49. o contorno de 3000 abre o painel "Móvel novo"');
  confere(await estaNaDivisao48(pagina), `49. o contorno de 3000 abre a pergunta "Dividir em módulos?" (${(await textoDoPainel(pagina)).slice(0, 160)})`);
  const texto = await textoDoPainel(pagina);
  for (const frase of [TOTAL_48, DIVIDIR_2_49, 'Criar 2 módulos']) {
    confere(texto.includes(frase), `49. a pergunta traz "${frase}"`);
  }
  confere((await erroDoPainel(pagina)) === '', '49. a pergunta não tem erro');
  confere(!(await temTeclado(pagina)), '49. a pergunta não tem teclado');
  const previa = await previaDoMovel(pagina);
  confere(Boolean(previa) && !previa.recusada, '49. a prévia não sai recusada');
  let divisas = await divisasNaTela(pagina);
  const [xMeio] = await naVistaExata(pagina, 2000, 0);
  confere(
    divisas.length === 1 && Math.abs(divisas[0].x - xMeio) <= 1,
    `49. uma divisa no meio da prévia, a 2000 mm (${JSON.stringify(divisas)}; x ${xMeio})`,
  );

  // "+": três módulos e duas divisas, a um terço e a dois terços; "Nicho" e de volta a "Balcão" mantêm 3; "−" leva a 2.
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(DIVIDIR_3_49) && (await textoDoPainel(pagina)).includes('Criar 3 módulos'),
    '49. "+" leva a 3 módulos',
  );
  divisas = await divisasNaTela(pagina);
  const [x1500] = await naVistaExata(pagina, 1500, 0);
  const [x2500] = await naVistaExata(pagina, 2500, 0);
  confere(
    divisas.length === 2 && Math.abs(divisas[0].x - x1500) <= 1 && Math.abs(divisas[1].x - x2500) <= 1,
    `49. duas divisas, a 1500 e a 2500 mm (${JSON.stringify(divisas)}; x ${x1500} e ${x2500})`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Nicho', exact: true }).click();
  await esperarEscolha(pagina, 'Nicho');
  confere(await escolhaMarcada(pagina, 'Nicho'), `49. "Nicho" fica marcado (${(await textoDoPainel(pagina)).slice(0, 300)})`);
  confere((await textoDoPainel(pagina)).includes('Criar 3 módulos'), '49. com "Nicho", a pergunta segue em 3 módulos');
  await painelDaVista(pagina).getByRole('button', { name: 'Balcão', exact: true }).click();
  await esperarEscolha(pagina, 'Balcão');
  confere((await textoDoPainel(pagina)).includes('Criar 3 módulos'), '49. de volta a "Balcão", continua 3 módulos');
  await botaoDoPainel(pagina, 'Menos módulos').click();
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes(DIVIDIR_2_49) && (await textoDoPainel(pagina)).includes('Criar 2 módulos'),
    '49. "−" volta a 2 módulos',
  );

  // "Salvar alterações" com a pergunta em 3: a prévia volta com 3 módulos e as duas divisas. Depois volta a 2.
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await pagina.waitForTimeout(300);
  await botaoSalvarDaVista(pagina, 'Salvar alterações').click();
  await esperarPainel(pagina);
  await pagina.waitForTimeout(400);
  confere(
    (await textoDoPainel(pagina)).includes(DIVIDIR_3_49) && (await textoDoPainel(pagina)).includes('Criar 3 módulos'),
    `49. "Salvar alterações" devolve a prévia com a pergunta em 3 (${(await textoDoPainel(pagina)).slice(0, 160)})`,
  );
  confere((await divisasNaTela(pagina)).length === 2, '49. depois de salvar, as duas divisas voltam');
  await botaoDoPainel(pagina, 'Menos módulos').click();
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes('Criar 2 módulos'), '49. volta a 2 módulos depois de salvar');

  // Enter não cria: a pergunta segue e nenhum móvel aparece.
  await pagina.evaluate(() => document.activeElement?.blur?.());
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(300);
  confere(
    (await estaNaDivisao48(pagina)) && !(await textoDaFaixa(pagina)).includes('A ferragem de união'),
    '49. Enter não cria e a pergunta segue na tela',
  );

  // "Criar 2 módulos": o painel fecha; a faixa diz "2 balcões..."; o desenho segue ligado; dois balcões de 1500 mm,
  // a 1500 mm um do outro.
  await botaoDoPainel(pagina, CRIAR_2_49).click();
  await pagina.waitForTimeout(300);
  confere(await painelSumiu(pagina), '49. "Criar 2 módulos" fecha o painel');
  const faixa = await textoDaFaixa(pagina);
  confere(faixa.includes('2 balcões. A ferragem de união não entra na lista.'), `49. a faixa diz "2 balcões..." (${faixa})`);
  confere(!faixa.includes(AVISO_AMBIENTE_49), '49. a faixa não traz o aviso de ambiente (o móvel ficou no cômodo)');
  confere(await desenhoLigado(pagina), '49. o desenho continua ligado depois de criar');
  const dois = moveisDoProjeto(await exportarProjeto(pagina));
  confere(dois.length === 2, `49. o projeto tem dois balcões (${dois.length})`);
  const xs = dois.map((m) => m.posicao?.translacao?.[0]).sort((a, b) => a - b);
  confere(xs.length === 2 && xs[1] - xs[0] === 1500, `49. os dois ficam a 1500 mm um do outro (${xs})`);
  const larguras = dois.map((m) => m.receita?.trechos?.[0]?.caixa?.largura);
  confere(larguras.every((l) => l === 1500), `49. cada balcão tem 1500 mm na receita (${JSON.stringify(larguras)})`);

  // "Desfazer" uma vez devolve o projeto igual ao de antes do risco.
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49. "Desfazer" devolve o projeto igual ao de antes do risco');

  // A pergunta de novo, nos três tamanhos: à vista, com a captura. (O projeto lido acima trocou de aba: liga-se o desenho.)
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  for (const tamanho of TELAS_48) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await conferirPergunta49(pagina, tamanho, rotulo);
    await capturar(pagina, `parede-49-${tamanho.width}.png`);
  }

  // "Cancelar" fecha a prévia e não grava nada: o projeto segue igual ao de antes do risco (o "Desfazer" acima o devolveu).
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);
  confere(await painelSumiu(pagina), '49. "Cancelar" fecha a prévia');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49. "Cancelar" não grava nada');

  // A altura de 3000 mm impede a divisão: sem a pergunta e sem "Criar". (O projeto lido acima trocou de aba.)
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_ALTO_3000_EXATO, { tremor: false });
  await pagina.waitForTimeout(600);
  confere(!(await estaNaDivisao48(pagina)), '49. altura de 3000: sem a pergunta "Dividir em módulos?"');
  confere(
    (await painelDaVista(pagina).getByRole('button', { name: 'Criar', exact: true }).count()) === 0,
    '49. altura de 3000: sem "Criar"',
  );
  const recusa = `${await erroDoPainel(pagina)}${await textoDaFaixa(pagina)}`;
  confere(recusa.trim().length > 0, `49. altura de 3000: a recusa aparece (${recusa.slice(0, 160)})`);
}, { escala: 2 });

// M5 (49b): os casos que a 49 não cobre. Sala de 4000 do bloco 49, com a caneta.
const CONTORNO_PAREDE_4001 = [[0, 42], [4001, 42], [4001, 866.6], [0, 866.6], [0, 42]];
const CONTORNO_300_3000 = [[503.4, 302], [3503.4, 302], [3503.4, 2996.6], [503.4, 2996.6], [503.4, 302]];
const TELA_820_1180 = { width: 820, height: 1180 };
const ligarDesenhoSeDesligado = async (pagina) => {
  if (!(await desenhoLigado(pagina))) await ligarDesenho(pagina);
};
const ALTURA_DA_RECUSA_49B = /A altura total de \d+ mm/;

await bloco('49b traço de 3000: Esc e "Desfazer" com a pergunta só tiram a prévia; risco reto põe o recado; contorno de 800 troca a prévia; dois cliques seguidos em 820 x 1180; "Balcão" recusado no meio; a tela inteira', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Dividir contorno 3000 b');
  await abrirSalaDeBaixo(pagina, { travada: true });
  const antes = await exportarProjeto(pagina);

  // (a) Esc com a pergunta na tela fecha a prévia, e nada é gravado.
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  confere(await estaNaDivisao48(pagina), '49b. (a) o contorno de 3000 abre a pergunta');
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  confere(await painelSumiu(pagina), '49b. (a) Esc fecha a prévia com a pergunta na tela');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49b. (a) Esc não grava nada');

  // (b) "Desfazer" da barra com a pergunta só tira a prévia: o projeto não muda e o desenho continua ligado.
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  confere(await estaNaDivisao48(pagina), '49b. (b) a pergunta está na tela');
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(await painelSumiu(pagina), '49b. (b) "Desfazer" tira a prévia e a pergunta');
  confere(await desenhoLigado(pagina), '49b. (b) o desenho continua ligado');
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49b. (b) "Desfazer" não muda o projeto');

  // (c) Risco reto com a pergunta: o recado manda criar ou cancelar o móvel novo, e a pergunta segue. Um contorno novo
  // de 800 troca a prévia e tira a pergunta; "Cancelar" depois não grava nada.
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  await riscarNaVista(pagina, [[2000, 300], [2000, 1200]], { tremor: false });
  await pagina.waitForTimeout(400);
  confere(
    (await textoDoPainel(pagina)).includes('Crie ou cancele o móvel novo primeiro.') && (await estaNaDivisao48(pagina)),
    `49b. (c) risco reto com a pergunta: o recado e a pergunta segue (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO, { tremor: false });
  await pagina.waitForTimeout(600);
  confere(!(await estaNaDivisao48(pagina)), '49b. (c) o contorno de 800 tira a pergunta');
  confere(
    (await textoDoPainel(pagina)).includes('Largura 800 mm'),
    `49b. (c) o contorno de 800 troca a prévia (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49b. (c) "Cancelar" depois não grava nada');

  // (d) A 820 x 1180, dois cliques seguidos: "Criar 2 módulos" (só dois móveis nascem; "Desfazer" devolve o projeto),
  // "Nicho" (marcado, pergunta na tela, nada criado), "+" (de 2 para 4) e "−" (de 4 para 2, com o rodapé que sobe
  // depois do primeiro toque). A parede de 4001 inteira.
  await pagina.setViewportSize(TELA_820_1180);
  await pagina.waitForTimeout(400);
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, CRIAR_2_49).dblclick();
  await pagina.waitForTimeout(400);
  confere(await painelSumiu(pagina), '49b. (d) dois cliques em "Criar 2 módulos" fecham o painel');
  const criados = moveisDoProjeto(await exportarProjeto(pagina));
  confere(criados.length === 2, `49b. (d) dois cliques em "Criar 2 módulos": só dois móveis nascem (${criados.length})`);
  await ligarDesenho(pagina);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49b. (d) "Desfazer" devolve o projeto igual ao de antes');

  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_PAREDE_4001, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  await painelDaVista(pagina).getByRole('button', { name: 'Nicho', exact: true }).dblclick();
  await esperarEscolha(pagina, 'Nicho');
  await pagina.waitForTimeout(300);
  confere(await escolhaMarcada(pagina, 'Nicho'), '49b. (d) dois cliques em "Nicho": Nicho marcado');
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 2 módulos'),
    `49b. (d) com "Nicho", a pergunta segue na tela com 2 módulos (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  confere(
    moveisDoProjeto(await exportarProjeto(pagina)).length === 0,
    '49b. (d) "Nicho" com dois cliques não cria nada',
  );
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_PAREDE_4001, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Mais módulos').dblclick();
  await pagina.waitForTimeout(400);
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 4 módulos'),
    `49b. (d) "+" em dois cliques leva de 2 a 4 módulos (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  // Toque duplo em "−" no centro do botão (como `dblclick`): o rodapé sobe depois do primeiro toque, mas o centro do
  // botão ainda é de "−" (a caixa vai de 580 a 624 px, e o toque é em 622), então os dois toques contam: 4 → 2. As caixas
  // de "−" e "Cancelar" são lidas antes e depois do primeiro toque, e vão para o log.
  const menos = await botaoDoPainel(pagina, 'Menos módulos').boundingBox();
  const ponto = { x: menos.x + menos.width / 2, y: menos.y + menos.height / 2 };
  const cancelarAntes = await botaoDoPainel(pagina, 'Cancelar').boundingBox();
  await pagina.mouse.click(ponto.x, ponto.y);
  const menosDepois = await botaoDoPainel(pagina, 'Menos módulos').boundingBox();
  const cancelarDepois = await botaoDoPainel(pagina, 'Cancelar').boundingBox();
  console.log(
    `  49b. (d) toque em "−" no centro (${ponto.x}, ${ponto.y}); "−" antes ${JSON.stringify(menos)}, depois ${JSON.stringify(menosDepois)}; ` +
      `"Cancelar" antes ${JSON.stringify(cancelarAntes)}, depois ${JSON.stringify(cancelarDepois)}`,
  );
  await pagina.mouse.click(ponto.x, ponto.y);
  await pagina.waitForTimeout(400);
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 2 módulos'),
    `49b. (d) "−" em dois cliques, de 4, deixa a pergunta aberta com 2 módulos (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );

  // Toque duplo em "+" perto da borda de baixo (6 px acima), de 3 para 4 (o primeiro "+" leva de 2 a 3). Com 4 a conta
  // "Dividir em…" muda de tamanho e o rodapé sobe: o segundo toque cai em "Criar 4 módulos", que não age nos 500 ms depois
  // do "+". Sem essa regra, quatro móveis nasceriam sem a pessoa pedir (quebra de propósito). Quem está debaixo do segundo
  // toque é conferido, para o teste não passar sem provar a regra. O relógio da página fica parado nestes toques
  // (`fixarRelogio`), para a regra não depender da pressa da máquina.
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes('Criar 3 módulos'), '49b. (d) "+" leva de 2 a 3 para o toque da borda');
  await pagina.waitForTimeout(600);
  const mais3 = await botaoDoPainel(pagina, 'Mais módulos').boundingBox();
  const baixo = { x: mais3.x + mais3.width / 2, y: mais3.y + mais3.height - 6 };
  await fixarRelogio(pagina);
  await pagina.mouse.click(baixo.x, baixo.y);
  await pagina.waitForTimeout(100);
  const embaixo = await pagina.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.closest('button')?.textContent.trim() ?? '', baixo);
  confere(embaixo === 'Criar 4 módulos', `49b. (d) depois do primeiro toque, "Criar 4 módulos" está debaixo do dedo (${embaixo || 'nenhum botão'})`);
  await pagina.mouse.click(baixo.x, baixo.y);
  await pagina.waitForTimeout(400);
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 4 módulos'),
    `49b. (d) toque duplo na borda de baixo de "+": o segundo cai em "Criar 4 módulos", que não age; a pergunta segue com 4 (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  // "Cancelar" logo depois do "−" também não age (o mesmo relógio parado): a pergunta segue aberta com 3 módulos.
  await botaoDoPainel(pagina, 'Menos módulos').click();
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(400);
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 3 módulos'),
    `49b. (d) "Cancelar" logo depois do "−" não age; a pergunta segue com 3 (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await soltarRelogio(pagina);
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);

  // (e) "Balcão" recusado no meio da pergunta: "Aéreo" com 3, "Balcão" (a altura de 2700 recusa), "Aéreo" de volta com 3.
  // O desenho segue ligado depois do "Cancelar" de (d): só se liga se estiver desligado.
  await ligarDesenhoSeDesligado(pagina);
  await riscarNaVista(pagina, CONTORNO_300_3000, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  await painelDaVista(pagina).getByRole('button', { name: 'Aéreo', exact: true }).click();
  await esperarEscolha(pagina, 'Aéreo');
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes('Criar 3 módulos'), '49b. (e) "Aéreo" com "+" leva a 3 módulos');
  await painelDaVista(pagina).getByRole('button', { name: 'Balcão', exact: true }).click();
  await esperarEscolha(pagina, 'Balcão');
  await pagina.waitForTimeout(300);
  confere(
    !(await estaNaDivisao48(pagina)) && ALTURA_DA_RECUSA_49B.test(await textoDoPainel(pagina)),
    `49b. (e) "Balcão" recusa a altura no meio, sem pergunta (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Aéreo', exact: true }).click();
  await esperarEscolha(pagina, 'Aéreo');
  await pagina.waitForTimeout(300);
  confere(
    (await estaNaDivisao48(pagina)) && (await textoDoPainel(pagina)).includes('Criar 3 módulos'),
    `49b. (e) "Aéreo" de volta com 3 módulos (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);

  // (f) A 820 x 1180, com a pergunta de 2 módulos na tela: título, frase, "−", "+", "Cancelar" e "Criar" à vista e inteiros.
  await ligarDesenhoSeDesligado(pagina);
  await riscarNaVista(pagina, CONTORNO_3000_EXATO, { tremor: false });
  await esperarPainel(pagina);
  await pagina.waitForTimeout(600);
  await conferirPergunta49(pagina, TELA_820_1180, '820 x 1180');
  await capturar(pagina, 'parede-49b-820.png');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '49b. (f) "Cancelar" no fim não grava nada');
}, { escala: 2 });

// Fixa o relógio da página (Date.now) no instante de agora; `soltarRelogio` devolve o de verdade. Só para um teste que
// depende de passar de 500 ms (o "Cancelar" depois do "−"), sem contar com a pressa da máquina.
async function fixarRelogio(pagina) {
  await pagina.evaluate(() => {
    window.__dateNowReal = window.__dateNowReal ?? Date.now;
    const agora = Date.now();
    Date.now = () => agora;
  });
}
async function soltarRelogio(pagina) {
  await pagina.evaluate(() => {
    if (window.__dateNowReal) Date.now = window.__dateNowReal;
  });
}

// M6b (50): balcão de 800 com divisória e largura maior que a chapa: "Criar ao lado" no lugar da pergunta de dividir. A
// diferença (2200 mm) vira 1 módulo vazio ao lado; o balcão fica como está. Sala de 4000 do bloco 48 (`balcaoComDivisoria`:
// o balcão de 500 a 1300 mm, a divisória a 900 mm).
const TOTAL_50 = '3000 mm passa da chapa (2750 × 1850 mm).';
const ESTE_BALCAO_50 = 'Este balcão já tem peças por dentro e fica com 800 mm.';
const CRIAR_1_50 = 'Criar ao lado 1 módulo vazio de 2200 mm?';
const CRIAR_2_50 = 'Criar ao lado 2 módulos vazios de 1100 mm?';
const UNIAO_50 = 'A ferragem que une os módulos ainda não é gerada pelo programa';
const FAIXA_1_50 = 'Balcão com 1 módulo vazio ao lado. A ferragem de união não entra na lista.';
const estaNaPergunta50 = async (pagina) => (await textoDoPainel(pagina)).includes('Criar ao lado ');
// A largura (soma das caixas da receita) e o x da translação, em mm, de um móvel do projeto exportado.
const largura50 = (m) => (m?.receita?.trechos ?? []).reduce((soma, t) => soma + (t.caixa?.largura ?? 0), 0);
const x50 = (m) => m?.posicao?.translacao?.[0] ?? null;
const perto50 = (a, b) => a !== null && b !== null && Math.abs(a - b) <= 2;
// O x da face, em mm, da esquerda do móvel: a translação tem a rotação de -1 em X (o eixo da face vai para o outro lado),
// e o balcão de antes começa em 500 mm (a sala de 4000 do bloco).
const faceEsq50 = (m, balcaoAntes) => 500 + x50(balcaoAntes) - x50(m);
// O interior e as frentes do trecho reto (`receita.trechos[0]`): o `Movel` não tem `interior`. No JSON, o interior é
// `{no, conteudo: {tipo: "livre" | "dividido", valor}}`, e as frentes são uma lista que sempre sai gravada (vazia ou não).
const interiorDoTrecho50 = (m) => m?.receita?.trechos?.[0]?.interior;
const frentesDoTrecho50 = (m) => m?.receita?.trechos?.[0]?.frentes;
// A junção: a borda do balcão e a do módulo com folga de 0,01 mm. A folga de 2 mm (`perto50`) fica só para o número que
// vem do toque.
const encosta50 = (a, b) => a !== null && b !== null && Math.abs(a - b) <= 0.01;
// Módulo vazio: `frentes` gravada como lista vazia (se o campo faltar, falha); o interior é livre e sem itens; sem bancada.
const ehModuloVazio50 = (m) => {
  const t = m?.receita?.trechos?.[0];
  return (
    Array.isArray(t?.frentes) &&
    t.frentes.length === 0 &&
    t?.interior?.conteudo?.tipo === 'livre' &&
    Array.isArray(t.interior.conteudo.valor) &&
    t.interior.conteudo.valor.length === 0 &&
    m.bancada === undefined
  );
};
// A translação de um móvel igual à de outro, número por número (===).
const translacaoIgual50 = (a, b) =>
  Array.isArray(a?.posicao?.translacao) &&
  Array.isArray(b?.posicao?.translacao) &&
  a.posicao.translacao.length === b.posicao.translacao.length &&
  a.posicao.translacao.every((v, i) => v === b.posicao.translacao[i]);

// A pergunta "Criar ao lado" (M6b): a frase em negrito, "−", "+", "Voltar" e "Criar 1 módulo" à vista e sem rolar; as
// outras frases podem rolar.
async function conferirPergunta50(pagina, tamanho, rotulo) {
  await conferirBotoes47(pagina, tamanho, ['Voltar', 'Criar 1 módulo'], `pergunta 50 ${rotulo}`);
  await conferirMaisMenos48(pagina, tamanho, rotulo);
  const medidas = await pagina.evaluate(() => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    const m = miolo ? miolo.getBoundingClientRect() : { top: 0, bottom: window.innerHeight };
    const pergunta = [...document.querySelectorAll('section.painel-croqui .painel-frase strong')].find((e) =>
      e.textContent.startsWith('Criar ao lado '),
    );
    const r = pergunta ? pergunta.getBoundingClientRect() : null;
    return {
      pergunta: r !== null && r.top >= m.top - 1 && r.bottom <= m.bottom + 1 && r.left >= 0 && r.right <= window.innerWidth,
      lateral: document.documentElement.scrollWidth - window.innerWidth,
    };
  });
  const titulo = await painelDaVista(pagina).locator('.painel-titulo').boundingBox();
  confere(
    titulo !== null && titulo.x >= 0 && titulo.x + titulo.width <= tamanho.width && titulo.y >= 0 && titulo.y + titulo.height <= tamanho.height,
    `50. ${rotulo}: o título do painel está inteiro na janela (${JSON.stringify(titulo)})`,
  );
  confere(medidas.pergunta, `50. ${rotulo}: a frase "Criar ao lado" em negrito está à vista no miolo`);
  confere(medidas.lateral <= 0, `50. ${rotulo}: sem rolagem lateral na página (${medidas.lateral} px)`);
}

await bloco('50 balcão com divisória e largura maior que a chapa: "Criar ao lado" pergunta, "+" e "Voltar"; "Criar 1 módulo" (o balcão fica, o módulo vazio encosta); "Do canto direito"; diferença menor que 300; 402 e 375', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Criar ao lado');
  await balcaoComDivisoria(pagina);
  const antes = await exportarProjeto(pagina);
  confere(moveisDoProjeto(antes).length === 1, `50. a sala tem um balcão com divisória (${moveisDoProjeto(antes).length})`);
  const balcao = moveisDoProjeto(antes)[0];
  confere(perto50(largura50(balcao), 800), `50. o balcão tem 800 mm (${largura50(balcao)})`);

  // 1. Largura 3000: a pergunta com as frases, sem erro e sem teclado; "−" desabilitado com 1; "+" leva a 2; "Voltar"
  // devolve o painel com 3000.
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '3000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  let texto = await textoDoPainel(pagina);
  confere(await estaNaPergunta50(pagina), `50. 3000 com divisória abre a pergunta "Criar ao lado" (${texto.slice(0, 200)})`);
  for (const frase of [TOTAL_50, ESTE_BALCAO_50, CRIAR_1_50, UNIAO_50]) {
    confere(texto.includes(frase), `50. a pergunta traz "${frase}"`);
  }
  confere((await erroDoPainel(pagina)) === '', '50. a pergunta não tem erro');
  confere(!(await temTeclado(pagina)), '50. a pergunta não tem teclado');
  confere(await botaoDoPainel(pagina, 'Menos módulos').isDisabled(), '50. "−" desabilitado com 1 módulo');
  await botaoDoPainel(pagina, 'Mais módulos').click();
  await pagina.waitForTimeout(600);
  texto = await textoDoPainel(pagina);
  confere(texto.includes(CRIAR_2_50) && texto.includes('Criar 2 módulos'), `50. "+" leva a 2 módulos de 1100 mm (${texto.slice(0, 200)})`);
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);
  confere(
    !(await estaNaPergunta50(pagina)) && (await numeroDoCampo(pagina, 'Largura')) === 3000,
    '50. "Voltar" devolve o painel com 3000',
  );

  // 5. A pergunta de novo, em 402 x 714 e 375 x 667: à vista, com captura. Depois, de volta a 1180 x 820.
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere(await estaNaPergunta50(pagina), '50. "Confirmar" abre a pergunta de novo');
  for (const tamanho of [IPHONE_402, { width: 375, height: 667 }]) {
    const rotulo = `${tamanho.width} x ${tamanho.height}`;
    await pagina.setViewportSize(tamanho);
    await pagina.waitForTimeout(400);
    await conferirPergunta50(pagina, tamanho, rotulo);
    await capturar(pagina, `parede-50-${tamanho.width}.png`);
  }
  await pagina.setViewportSize({ width: 1180, height: 820 });
  await pagina.waitForTimeout(600);

  // 2. "Criar 1 módulo": a faixa diz a frase; o balcão fica com 800 no lugar (x 500); o módulo vazio de 2200 encosta à
  // direita dele (x 1300) e a vista mostra os dois; "Desfazer" uma vez devolve o projeto igual ao de antes.
  const formasAntes = await formasDaVista(pagina);
  await botaoDoPainel(pagina, 'Criar 1 módulo').click();
  await pagina.waitForTimeout(300);
  confere(await painelSumiu(pagina), '50. "Criar 1 módulo" fecha o painel');
  confere((await textoDaFaixa(pagina)).includes(FAIXA_1_50), `50. a faixa diz "${FAIXA_1_50}" (${await textoDaFaixa(pagina)})`);
  await pagina.waitForTimeout(300);
  confere((await formasDaVista(pagina)) > formasAntes, `50. a vista mostra o módulo novo (formas ${formasAntes} -> ${await formasDaVista(pagina)})`);
  const criado = moveisDoProjeto(await exportarProjeto(pagina));
  confere(criado.length === 2, `50. o projeto tem dois móveis (${criado.length})`);
  const fica = criado.find((m) => perto50(largura50(m), 800));
  const novo = criado.find((m) => perto50(largura50(m), 2200));
  confere(fica !== undefined && translacaoIgual50(fica, balcao), `50. o balcão fica no mesmo lugar: a translação é igual à de antes (${JSON.stringify(fica?.posicao?.translacao)} de ${JSON.stringify(balcao?.posicao?.translacao)})`);
  confere(interiorDoTrecho50(balcao)?.conteudo?.tipo === 'dividido', '50. o balcão de antes tem a divisória no interior (sem ela, o resto não prova nada)');
  confere(fica !== undefined && isDeepStrictEqual(interiorDoTrecho50(fica), interiorDoTrecho50(balcao)), '50. o balcão tem o mesmo interior de antes (receita.trechos[0].interior)');
  confere(fica !== undefined && isDeepStrictEqual(frentesDoTrecho50(fica), frentesDoTrecho50(balcao)), '50. o balcão tem as mesmas frentes de antes (receita.trechos[0].frentes)');
  confere(novo !== undefined && ehModuloVazio50(novo), '50. o módulo novo é vazio: frentes = [] gravado, interior livre sem itens, sem bancada');
  // A borda direita do balcão (o x da face onde ele acaba) é a esquerda dele mais a largura: o módulo vazio encosta nela.
  const bordaDoBalcao50 = faceEsq50(balcao, balcao) + largura50(balcao);
  confere(novo !== undefined && encosta50(faceEsq50(novo, balcao), bordaDoBalcao50), `50. o módulo vazio de 2200 encosta à borda direita do balcão, em ${bordaDoBalcao50} (${faceEsq50(novo, balcao)})`);
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '50. "Desfazer" devolve o projeto igual ao de antes');

  // 3. "Do canto direito" com 100 digitado e largura 3000: a mesma pergunta. Com a distância digitada, o conjunto vai para
  // ela: "Criar 1 módulo" leva o balcão a F50 - 100 - 800 (F50 é a medida da parede) e o módulo vazio nasce à
  // esquerda dele, 2200 mm antes.
  // "Desfazer" devolve o projeto igual. (O caso sem distância digitada é o 3b, logo abaixo.)
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  // F50 é a medida da parede, lida ao abrir (como no 43b): conforme a escala da folha, o traço dá 3999 ou 4001.
  const F50 = (await numeroDoCampo(pagina, 'Do canto esquerdo')) + (await numeroDoCampo(pagina, 'Largura')) + (await numeroDoCampo(pagina, 'Do canto direito'));
  confere(Math.abs(F50 - 4000) <= 2, `50. a parede tem 4000 mm, com 2 de folga (${F50})`);
  const balcaoEm50 = F50 - 100 - 800;
  const vazioEm50 = balcaoEm50 - 2200;
  await campoDoPainel(pagina, 'Do canto direito').click();
  await digitarNoTeclado(pagina, '100');
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '3000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere(
    (await estaNaPergunta50(pagina)) && (await textoDoPainel(pagina)).includes(CRIAR_1_50),
    `50. "Do canto direito" 100 com 3000 abre a mesma pergunta (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Criar 1 módulo').click();
  await pagina.waitForTimeout(300);
  const noCanto = moveisDoProjeto(await exportarProjeto(pagina));
  const balcaoDoCanto = noCanto.find((m) => perto50(largura50(m), 800));
  const novoDoCanto = noCanto.find((m) => perto50(largura50(m), 2200));
  confere(encosta50(faceEsq50(balcaoDoCanto, balcao), balcaoEm50), `50. canto direito: o balcão fica em ${balcaoEm50} (${faceEsq50(balcaoDoCanto, balcao)})`);
  confere(encosta50(faceEsq50(novoDoCanto, balcao), vazioEm50), `50. canto direito: o módulo vazio nasce à esquerda, em ${vazioEm50} (${faceEsq50(novoDoCanto, balcao)})`);
  confere(novoDoCanto !== undefined && ehModuloVazio50(novoDoCanto), '50. canto direito: o módulo novo é vazio (frentes = [], interior livre sem itens, sem bancada)');
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '50. canto direito: "Desfazer" devolve o projeto igual');

  // 3b. Canto direito SEM distância digitada: "Confirmar" com 100 leva o balcão ao canto (F50 - 900); depois toca nele, toca
  // "Do canto direito" sem digitar (passa o canto para a direita), digita só a largura 3000 e "Criar 1 módulo". O balcão
  // tem de ficar igual ao exportado antes (===, número por número) e o módulo vazio encosta à esquerda dele, em F50 - 3100.
  // "Desfazer" devolve o projeto de antes da criação.
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto direito').click();
  await digitarNoTeclado(pagina, '100');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const noCantoAntes = moveisDoProjeto(await exportarProjeto(pagina));
  const balcaoNoCanto = noCantoAntes.find((m) => perto50(largura50(m), 800));
  confere(balcaoNoCanto !== undefined && encosta50(faceEsq50(balcaoNoCanto, balcao), balcaoEm50), `50. 3b: "Do canto direito" 100 leva o balcão a ${balcaoEm50} (${balcaoNoCanto ? faceEsq50(balcaoNoCanto, balcao) : 'sem balcão'})`);
  const antesDeCriar = await exportarProjeto(pagina);
  // O balcão agora vai de F50 - 900 a F50 - 100: o toque no corpo, 200 mm da esquerda dele, como o [700, 400] de antes; 400 mm cai
  // na divisória, que agora está a 400 mm da esquerda dele.
  await tocarNaVista(pagina, balcaoEm50 + 200, 400);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto direito').click();
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '3000');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  confere(
    (await estaNaPergunta50(pagina)) && (await textoDoPainel(pagina)).includes(CRIAR_1_50),
    `50. 3b: canto direito sem distância digitada e 3000 abrem a mesma pergunta (${(await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  await pagina.waitForTimeout(600);
  await botaoDoPainel(pagina, 'Criar 1 módulo').click();
  await pagina.waitForTimeout(300);
  const depoisDoCanto = moveisDoProjeto(await exportarProjeto(pagina));
  const balcaoDepois = depoisDoCanto.find((m) => perto50(largura50(m), 800));
  const novoDepois = depoisDoCanto.find((m) => perto50(largura50(m), 2200));
  confere(
    balcaoDepois !== undefined && balcaoNoCanto !== undefined && translacaoIgual50(balcaoDepois, balcaoNoCanto),
    `50. 3b: o balcão não sai do lugar: a translação é igual à exportada (${JSON.stringify(balcaoDepois?.posicao?.translacao)} de ${JSON.stringify(balcaoNoCanto?.posicao?.translacao)})`,
  );
  confere(novoDepois !== undefined && encosta50(faceEsq50(novoDepois, balcao), vazioEm50), `50. 3b: o módulo vazio encosta à esquerda do balcão, em ${vazioEm50} (${novoDepois ? faceEsq50(novoDepois, balcao) : 'sem módulo'})`);
  confere(novoDepois !== undefined && ehModuloVazio50(novoDepois), '50. 3b: o módulo novo é vazio (frentes = [], interior livre sem itens, sem bancada)');
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antesDeCriar, await exportarProjeto(pagina)), '50. 3b: "Desfazer" devolve o projeto de antes da criação');
  // Um "Desfazer" a mais desfaz o canto (o balcão volta a 500, onde o bloco 4 começa).
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(antes, await exportarProjeto(pagina)), '50. 3b: o segundo "Desfazer" devolve o balcão ao lugar de antes (projeto igual ao de antes do canto)');

  // 4. Diferença menor que 300: o balcão vai para 2600 (cabe na chapa); com 2800, a diferença é 200: o erro no painel,
  // sem pergunta, com 2800 no campo, e "Cancelar" não grava nada.
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '2600');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const com2600 = await exportarProjeto(pagina);
  confere(perto50(largura50(moveisDoProjeto(com2600)[0]), 2600), `50. o balcão vai para 2600 (${largura50(moveisDoProjeto(com2600)[0])})`);
  await tocarNaVista(pagina, ...P46_TOQUE_VAO);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '2800');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(300);
  const erro = await erroDoPainel(pagina);
  confere(
    !(await estaNaPergunta50(pagina)) && erro.includes('é menor que um módulo (mínimo 300 mm)') && erro.includes('200 mm'),
    `50. com 2800 (diferença de 200 mm): o erro no painel, sem pergunta (${erro || (await textoDoPainel(pagina)).slice(0, 200)})`,
  );
  confere((await numeroDoCampo(pagina, 'Largura')) === 2800, '50. o 2800 digitado fica no campo');
  await botaoDoPainel(pagina, 'Cancelar').click();
  await pagina.waitForTimeout(300);
  confere(isDeepStrictEqual(com2600, await exportarProjeto(pagina)), '50. o erro não grava nada ("Cancelar")');
}, { escala: 2 });

// ---- Bloco 51 (Q3c): a tubulação do ponto gravado. Os lados ligam e desligam, o painel fica aberto, as faixas e a
// legenda aparecem. A medida digitada, a pergunta "Tirar o caminho…", o painel no celular ficam nos blocos 51b a 51e.
const LEGENDA_COM_FAIXA_51 =
  'Faixa tracejada: caminho provável da tubulação, como foi informado. Não fure sem conferir. Sem faixa não quer dizer que está livre.';
const SECAO_DA_TUBULACAO = 'A tubulação passa por:';
const EXEMPLO_V29 = join(AQUI, '..', '..', 'arquivo', 'tests', 'dados', 'exemplo-v29.axarq');

// O registro de água da vista (o único da sala), como o projeto exportado o traz: `null` se não há.
async function pontoDeAgua(pagina) {
  const projeto = await exportarProjeto(pagina);
  const achado = Object.entries(projeto.pontos ?? {}).find(([, p]) => p.tipo === 'registro_de_agua');
  return achado ? { id: achado[0], ...achado[1] } : null;
}

// Os sentidos de cada caminho gravado, na ordem em que estão no projeto (ex.: [['cima'], ['baixo']]).
const sentidosDoCano = (ponto) => (ponto?.cano ?? []).map((c) => c.trechos.map((t) => t.sentido));

// Sala de 4 x 3 com a largura travada, a vista de baixo aberta, e um registro de água a 1230 mm, altura 1100, gravado.
async function registroDeAguaGravado(pagina) {
  await abrirSalaDeBaixo(pagina, { travada: true });
  await armarTipo(pagina, 'Registro de água');
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  // A distância se confirma digitando (um toque só põe a prévia): 1230 no canto esquerdo, como a 32.
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '1230');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '1100');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '51. "Confirmar" fecha o painel do ponto novo');
  await pagina.waitForTimeout(300);
}

// O botão de um lado da grade "A tubulação passa por:" do painel aberto.
const ladoNoPainel = (pagina, nome) =>
  painelDaVista(pagina).locator('.lados-da-tubulacao').getByRole('button', { name: nome, exact: true });

// O texto das linhas da seção da tubulação (`.painel-rotulo` dentro de `.tubulacao-do-ponto`).
const linhasDaTubulacao = (pagina) =>
  painelDaVista(pagina).locator('.tubulacao-do-ponto .painel-rotulo').allInnerTexts();

// Os caixas das faixas do ponto na vista (um por caminho), em px da tela.
const caixasDasFaixas = (pagina, id) =>
  pagina
    .locator(`svg.vista-da-parede g.tubulacao g[data-ponto="${id}"] polyline.faixa-da-tubulacao`)
    .evaluateAll((els) =>
      els.map((el) => {
        const r = el.getBoundingClientRect();
        return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, pontos: el.getAttribute('points') };
      }),
    );

// Dois pontos da tela (px) a até `tol` px um do outro, nos dois eixos.
const perto = (a, b, tol = 1) => Math.abs(a[0] - b[0]) <= tol && Math.abs(a[1] - b[1]) <= tol;

// Os vértices, em px da tela, de cada faixa desenhada (de um ponto `id`, ou de todas). A `points` está nas unidades do
// svg, que são px da tela (o mesmo que o `naVistaExata` soma à borda).
function verticesDaFaixa(pagina, id = null) {
  const seletor = id
    ? `svg.vista-da-parede g.tubulacao g[data-ponto="${id}"] polyline.faixa-da-tubulacao`
    : 'svg.vista-da-parede g.tubulacao polyline.faixa-da-tubulacao';
  return pagina.locator(seletor).evaluateAll((els) =>
    els.map((el) => {
      const svg = el.ownerSVGElement;
      const r = svg.getBoundingClientRect();
      return el
        .getAttribute('points')
        .trim()
        .split(/\s+/)
        .map((par) => {
          const [x, y] = par.split(',').map(Number);
          return [r.left + svg.clientLeft + x, r.top + svg.clientTop + y];
        });
    }),
  );
}

// O centro do círculo do ponto `id` na vista, em px da tela.
async function centroDoPonto(pagina, id) {
  return pagina.locator(`svg.vista-da-parede g.ponto-da-parede[data-ponto="${id}"] circle`).evaluate((c) => {
    const r = c.getBoundingClientRect();
    return [r.left + r.width / 2, r.top + r.height / 2];
  });
}

// Fecha o painel que estiver aberto (Fechar ou Cancelar) e toca o ponto `id` de novo: o painel sai do projeto, não da tela.
async function reabrirPonto(pagina, id) {
  if ((await painelDaVista(pagina).count()) > 0) {
    const rotulo = (await botaoDoPainel(pagina, 'Fechar').count()) > 0 ? 'Fechar' : 'Cancelar';
    await botaoDoPainel(pagina, rotulo).click();
    await painelSumiu(pagina);
  }
  const [x, y] = await centroDoPonto(pagina, id);
  await tocarPx(pagina, x, y);
  await esperarPainel(pagina);
  await pagina.waitForTimeout(300);
}

await bloco('51 registro de água: Cima e Baixo ligam com o painel aberto; as linhas, as faixas e a legenda', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tubulação');
  await registroDeAguaGravado(pagina);
  await tocarNaVista(pagina, 1230, 1100);
  await esperarPainel(pagina);
  confere((await textoDoPainel(pagina)).includes(SECAO_DA_TUBULACAO), '51. o ponto gravado mostra "A tubulação passa por:"');
  confere(
    (await ladoNoPainel(pagina, 'Cima').count()) === 1 && (await ladoNoPainel(pagina, 'Baixo').count()) === 1,
    '51. a grade tem "Cima" e "Baixo" (e os outros dois)',
  );
  confere(
    JSON.stringify(await linhasDaTubulacao(pagina)) === JSON.stringify([SECAO_DA_TUBULACAO, 'Não informado']),
    `51. sem lado ligado: "Não informado" (${JSON.stringify(await linhasDaTubulacao(pagina))})`,
  );
  confere((await botaoDoPainel(pagina, 'Cancelar').count()) === 1, '51. antes de gravar um lado, o rodapé diz "Cancelar"');

  // Cima e Baixo, um depois do outro, com o painel aberto o tempo todo (o painel não pode fechar nem ficar velho).
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(400);
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await ladoNoPainel(pagina, 'Cima').getAttribute('aria-pressed')) === 'true',
    '51. "Cima" grava e o painel continua aberto, com "Cima" marcado',
  );
  confere(
    (await linhasDaTubulacao(pagina)).includes('Cima: sobe até o teto'),
    `51. a linha diz "Cima: sobe até o teto" (${JSON.stringify(await linhasDaTubulacao(pagina))})`,
  );
  await ladoNoPainel(pagina, 'Baixo').click();
  await pagina.waitForTimeout(400);
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await ladoNoPainel(pagina, 'Baixo').getAttribute('aria-pressed')) === 'true',
    '51. "Baixo", logo depois de "Cima", também grava e o painel continua aberto',
  );
  const linhas = await linhasDaTubulacao(pagina);
  confere(
    linhas.includes('Cima: sobe até o teto') && linhas.includes('Baixo: desce até o piso'),
    `51. as linhas dizem "Cima: sobe até o teto" e "Baixo: desce até o piso" (${JSON.stringify(linhas)})`,
  );
  confere((await botaoDoPainel(pagina, 'Fechar').count()) === 1, '51. depois de gravar um lado, o rodapé diz "Fechar"');
  confere(
    (await painelDaVista(pagina).locator('.legenda-da-tubulacao').count()) === 0,
    '51. a legenda fica embaixo da folha, não dentro do painel',
  );
  confere(
    (await pagina.locator('section.vista-parede p.legenda-da-tubulacao').innerText()) === LEGENDA_COM_FAIXA_51,
    '51. a legenda inteira: "Faixa tracejada: ... Sem faixa não quer dizer que está livre."',
  );

  const ponto = await pontoDeAgua(pagina);
  confere(
    JSON.stringify(sentidosDoCano(ponto)) === JSON.stringify([['cima'], ['baixo']]),
    `51. o projeto exportado traz cano [cima], [baixo] (${JSON.stringify(sentidosDoCano(ponto))})`,
  );
  const [xPonto, yPonto] = await naVistaExata(pagina, 1230, 1100);
  const [, yTeto] = await naVistaExata(pagina, 1230, 2700);
  const [, yPiso] = await naVistaExata(pagina, 1230, 0);
  const caixas = await caixasDasFaixas(pagina, ponto.id);
  const sobe = caixas.find((c) => Math.abs(c.top - yTeto) <= 1 && Math.abs(c.bottom - yPonto) <= 1);
  const desce = caixas.find((c) => Math.abs(c.top - yPonto) <= 1 && Math.abs(c.bottom - yPiso) <= 1);
  const centro = (c) => (c.left + c.right) / 2;
  confere(caixas.length === 2, `51. duas faixas, uma por lado (${caixas.length})`);
  confere(
    sobe !== undefined && Math.abs(centro(sobe) - xPonto) <= 1,
    `51. a faixa de cima vai do ponto até o teto, ±1 px (${JSON.stringify(caixas)}; ponto ${xPonto},${yPonto}; teto ${yTeto})`,
  );
  confere(
    desce !== undefined && Math.abs(centro(desce) - xPonto) <= 1,
    `51. a faixa de baixo vai do ponto até o piso, ±1 px (ponto ${xPonto},${yPonto}; piso ${yPiso})`,
  );

  // Dois "Desfazer" tiram um lado de cada vez: primeiro o Baixo, depois o Cima.
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere(
    JSON.stringify(sentidosDoCano(await pontoDeAgua(pagina))) === JSON.stringify([['cima']]),
    '51. o primeiro "Desfazer" tira só o Baixo',
  );
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere((await pontoDeAgua(pagina)).cano === undefined, '51. o segundo "Desfazer" tira o Cima: o ponto volta sem tubulação');
});

await bloco('51b medida digitada no ponto gravado: "Esquerda" grava só o caminho; o 900 fica no campo; "Confirmar" grava 900', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tubulação com medida');
  await registroDeAguaGravado(pagina);
  await tocarNaVista(pagina, 1230, 1100);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '900');
  await ladoNoPainel(pagina, 'Esquerda').click();
  await pagina.waitForTimeout(400);
  confere((await painelDaVista(pagina).count()) === 1, '51b. "Esquerda" não fecha o painel');
  confere((await valorDoCampo(pagina, 'Altura do piso')) === '900', `51b. o 900 digitado continua no campo (${await valorDoCampo(pagina, 'Altura do piso')})`);
  confere(
    (await linhasDaTubulacao(pagina)).includes('Esquerda: vai para a esquerda até o canto esquerdo'),
    `51b. a linha do "Esquerda" aparece (${JSON.stringify(await linhasDaTubulacao(pagina))})`,
  );
  // A vista ainda diz a altura gravada (1100). Não se exporta aqui: a exportação troca de aba e fecha o painel.
  confere(
    (await pagina.locator('svg.vista-da-parede text').filter({ hasText: 'h=1100' }).count()) === 1,
    '51b. a altura gravada continua 1100 (o rótulo da vista diz h=1100)',
  );
  // A linha vai do ponto (1230 mm, altura gravada 1100) até o canto esquerdo (x = 0), na mesma altura, ±1 px.
  const verticesAntes = await verticesDaFaixa(pagina);
  const noPonto = await naVistaExata(pagina, 1230, 1100);
  const noCanto = await naVistaExata(pagina, 0, 1100);
  confere(
    verticesAntes.length === 1 && verticesAntes[0].length === 2 && perto(verticesAntes[0][0], noPonto) && perto(verticesAntes[0][1], noCanto),
    `51b. a linha do "Esquerda" vai do ponto (${noPonto}) ao canto esquerdo (${noCanto}) (${JSON.stringify(verticesAntes)})`,
  );
  await botaoDoPainel(pagina, 'Confirmar').click();
  await pagina.waitForTimeout(400);
  const depois = await pontoDeAgua(pagina);
  confere(depois.altura === 900, `51b. "Confirmar" grava 900 (${depois.altura})`);
  const projeto51b = await exportarProjeto(pagina);
  const parede51b = projeto51b.paredes?.[depois.apoio.parede];
  // Visto de dentro da sala (ao norte da parede), o canto esquerdo é o `inicio` quando ele está a leste (x maior).
  const sentidoDoEsquerda = parede51b.inicio.x > parede51b.fim.x ? 'inicio' : 'fim';
  confere(
    sentidosDoCano(depois).length === 1 && depois.cano[0].trechos[0].sentido === sentidoDoEsquerda,
    `51b. o "Esquerda" grava o sentido ${sentidoDoEsquerda} (parede de x ${parede51b.inicio.x} a ${parede51b.fim.x}) (${JSON.stringify(sentidosDoCano(depois))})`,
  );
});

await bloco('51c tirar um caminho com curvas: a pergunta, "Voltar" mantém, "Tirar" tira e "Desfazer" devolve (registro do exemplo v29)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setInputFiles('input[type=file]', [arquivo('exemplo-v29.axarq', await readFile(EXEMPLO_V29))]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina
    .locator('article.projeto', { has: pagina.locator('h3:text-is("exemplo-v29")') })
    .getByRole('button', { name: /^Abrir/ })
    .click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  // A parede vai de x 0 a 3200 mm, no y 0. O toque em (800, 60) cai no trecho dela, sem texto de cota por cima.
  await abrirVistaEm(pagina, 800, 60);
  const ponto = await pontoDeAgua(pagina);
  confere(ponto !== null, '51c. o exemplo v29 tem o registro de água');
  const id = ponto.id;
  // A posição do ponto na vista (mm do canto esquerdo visto de dentro), pelo mesmo cálculo do bloco 32.
  const parede51c = (await exportarProjeto(pagina)).paredes[ponto.apoio.parede];
  const comprimento51c = Math.hypot(parede51c.fim.x - parede51c.inicio.x, parede51c.fim.y - parede51c.inicio.y);
  const xDoPonto51c = posicaoNoInicio(parede51c, ponto.apoio.posicao, comprimento51c);
  const faixa = pagina.locator(`svg.vista-da-parede g.tubulacao g[data-ponto="${id}"] polyline`);
  confere((await faixa.count()) === 1, `51c. o caminho do registro aparece como uma faixa (${await faixa.count()})`);
  confere(
    (await faixa.getAttribute('points')).trim().split(/\s+/).length === 4,
    `51c. a faixa tem quatro vértices (${await faixa.getAttribute('points')})`,
  );
  // Sem exportar daqui até o "Desfazer": a exportação troca de aba e fecha o painel.
  const [x, y] = await pagina
    .locator(`svg.vista-da-parede g.ponto-da-parede[data-ponto="${id}"] circle`)
    .evaluate((c) => {
      const r = c.getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    });
  await tocarPx(pagina, x, y);
  await esperarPainel(pagina);
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(300);
  confere(
    (await textoDoPainel(pagina)).includes('Tirar o caminho com 2 curvas?'),
    '51c. desligar "Cima" pergunta "Tirar o caminho com 2 curvas?"',
  );
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);
  confere(
    (await faixa.getAttribute('points')).trim().split(/\s+/).length === 4,
    '51c. "Voltar" mantém o caminho: a faixa continua com quatro vértices',
  );
  // Os quatro vértices: o ponto, 500 para cima (até y 1600), 800 para a direita, e para cima até o teto (a mesma x).
  const vertices51c = (await verticesDaFaixa(pagina, id))[0] ?? [];
  const v0 = await naVistaExata(pagina, xDoPonto51c, 1100);
  const v1 = await naVistaExata(pagina, xDoPonto51c, 1600);
  const v2 = await naVistaExata(pagina, xDoPonto51c + 800, 1600);
  const n0 = await naVistaExata(pagina, 0, 1600);
  const n800 = await naVistaExata(pagina, 800, 1600);
  confere(
    vertices51c.length === 4 && perto(vertices51c[0], v0) && perto(vertices51c[1], v1) && perto(vertices51c[2], v2),
    `51c. os vértices seguem o caminho: ponto, 500 para cima, 800 para a direita (${JSON.stringify(vertices51c)}; esperado ${JSON.stringify([v0, v1, v2])})`,
  );
  confere(
    vertices51c.length === 4 &&
      Math.abs((vertices51c[2][0] - vertices51c[1][0]) - (n800[0] - n0[0])) <= 1 &&
      vertices51c[2][0] > vertices51c[1][0] &&
      Math.abs(vertices51c[3][0] - v2[0]) <= 1,
    '51c. o segundo trecho tem 800 mm (±1 px), vai para a direita, e o último sobe com a mesma x',
  );
  confere(
    (await textoDoPainel(pagina)).includes('vai 800 para a direita'),
    '51c. o painel diz "vai 800 para a direita" no caminho do "Cima"',
  );
  // "Voltar" devolve os campos. O registro do v29 fica numa parede solta (o painel diz "meça a partir da ponta
  // esquerda"), sem canto direito: volta o canto esquerdo e a altura, e só eles.
  const camposVoltaram = [];
  for (const nome of ['Do canto esquerdo', 'Do canto direito', 'Altura do piso']) {
    if ((await campoDoPainel(pagina, nome).count()) === 1) camposVoltaram.push(nome);
  }
  confere(
    JSON.stringify(camposVoltaram) === JSON.stringify(['Do canto esquerdo', 'Altura do piso']),
    `51c. "Voltar" devolve os campos da parede solta: canto esquerdo e altura (${JSON.stringify(camposVoltaram)})`,
  );
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(300);
  await botaoDoPainel(pagina, 'Tirar').click();
  await pagina.waitForTimeout(400);
  confere((await faixa.count()) === 0, '51c. "Tirar" tira o caminho: a faixa some');
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await botaoDoPainel(pagina, 'Fechar').count()) === 1,
    '51c. depois de "Tirar" o painel segue aberto com "Fechar"',
  );
  await botaoDaVista(pagina, 'Desfazer').click();
  await pagina.waitForTimeout(300);
  confere((await pontoDeAgua(pagina)).cano?.[0]?.trechos.length === 3, '51c. "Desfazer" devolve o caminho com 3 trechos');
  const pergunta = async () => (await textoDoPainel(pagina)).includes('Tirar o caminho com 2 curvas?');

  // Esc na pergunta é "Voltar": a pergunta sai, o painel fica e o "Cima" continua ligado.
  await reabrirPonto(pagina, id);
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(600);
  confere(await pergunta(), '51c. (Esc) "Cima" pergunta antes do Esc');
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(600);
  confere(!(await pergunta()), '51c. Esc na pergunta tira a pergunta');
  confere(
    (await painelDaVista(pagina).count()) === 1 && (await ladoNoPainel(pagina, 'Cima').getAttribute('aria-pressed')) === 'true',
    '51c. Esc na pergunta deixa o painel aberto com "Cima" ligado',
  );
  confere((await verticesDaFaixa(pagina, id))[0]?.length === 4, '51c. Esc na pergunta: o caminho continua com quatro vértices');

  // Enter na pergunta não faz nada: a pergunta, o painel e o caminho ficam.
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(600);
  confere(await pergunta(), '51c. (Enter) "Cima" pergunta antes do Enter');
  await pagina.keyboard.press('Enter');
  await pagina.waitForTimeout(400);
  confere(
    (await pergunta()) && (await painelDaVista(pagina).count()) === 1,
    '51c. Enter na pergunta não faz nada: a pergunta e o painel ficam',
  );
  confere((await verticesDaFaixa(pagina, id))[0]?.length === 4, '51c. Enter na pergunta: o caminho continua com quatro vértices');

  // Tocar no próprio ponto, com a pergunta na tela (depois dos 500 ms), mantém a pergunta.
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(600);
  confere(await pergunta(), '51c. (ponto) "Cima" pergunta antes do toque no ponto');
  const [xDoToque, yDoToque] = await centroDoPonto(pagina, id);
  await tocarPx(pagina, xDoToque, yDoToque);
  await pagina.waitForTimeout(400);
  confere(await pergunta(), '51c. tocar no próprio ponto, com a pergunta na tela, mantém a pergunta');
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);

  // Toque duplo em "Cima" com um tipo armado: o primeiro põe a pergunta; o segundo, no mesmo lugar e logo depois, cai
  // na vista e não põe ponto novo nem tira a pergunta (nos 500 ms depois de abrir).
  if ((await painelDaVista(pagina).count()) > 0) {
    const rotuloFechar = (await botaoDoPainel(pagina, 'Fechar').count()) > 0 ? 'Fechar' : 'Cancelar';
    await botaoDoPainel(pagina, rotuloFechar).click();
    await painelSumiu(pagina);
  }
  const pontosAntes = (await pontosDoProjeto(pagina)).length;
  await armarTipo(pagina, 'Tomada baixa');
  await reabrirPonto(pagina, id);
  const circulosAntes = await pagina.locator('svg.vista-da-parede g.ponto-da-parede[data-ponto]').count();
  const caixaCima = await ladoNoPainel(pagina, 'Cima').boundingBox();
  await ladoNoPainel(pagina, 'Cima').click();
  await tocarPx(pagina, caixaCima.x + caixaCima.width / 2, caixaCima.y + caixaCima.height / 2);
  await pagina.waitForTimeout(400);
  confere(await pergunta(), '51c. o toque duplo em "Cima", com o tipo armado, deixa a pergunta aberta');
  confere(
    (await pagina.locator('svg.vista-da-parede g.ponto-da-parede[data-ponto]').count()) === circulosAntes,
    '51c. o toque duplo em "Cima", com o tipo armado, não põe ponto na vista',
  );
  await botaoDoPainel(pagina, 'Voltar').click();
  await pagina.waitForTimeout(600);
  confere(
    (await pontosDoProjeto(pagina)).length === pontosAntes,
    `51c. o toque duplo em "Cima" não põe ponto no projeto (antes ${pontosAntes})`,
  );
});

// Os dois toques seguidos no centro de um botão (o segundo cai no que o rodapé vira, se o primeiro muda o painel).
async function duploToqueNo(pagina, locator) {
  const caixa = await locator.boundingBox();
  const x = caixa.x + caixa.width / 2;
  const y = caixa.y + caixa.height / 2;
  await pagina.mouse.click(x, y);
  await pagina.mouse.click(x, y);
}

// Abre o exemplo v29 na vista da parede de baixo, como o bloco 51c.
async function abrirVistaDoV29(pagina) {
  await pagina.setInputFiles('input[type=file]', [arquivo('exemplo-v29.axarq', await readFile(EXEMPLO_V29))]);
  await esperarTexto(pagina, 'guardado neste aparelho', 30_000).catch(() => {});
  await pagina.waitForSelector('article.projeto', { timeout: 30_000 });
  await pagina
    .locator('article.projeto', { has: pagina.locator('h3:text-is("exemplo-v29")') })
    .getByRole('button', { name: /^Abrir/ })
    .click();
  await pagina.waitForSelector('nav.abas', { timeout: 30_000 });
  await clicarAba(pagina, 'Croqui');
  await pagina.waitForSelector('svg.folha');
  await ajustar(pagina);
  await pagina.waitForTimeout(300);
  // A parede vai de x 0 a 3200 mm, no y 0. O toque em (800, 60) cai no trecho dela, sem texto de cota por cima.
  await abrirVistaEm(pagina, 800, 60);
}

// Toca no registro de água do exemplo v29 (o círculo do ponto na vista) e espera o painel dele.
async function tocarRegistroDoV29(pagina, id) {
  const [x, y] = await pagina
    .locator(`svg.vista-da-parede g.ponto-da-parede[data-ponto="${id}"] circle`)
    .evaluate((c) => {
      const r = c.getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    });
  await tocarPx(pagina, x, y);
  await esperarPainel(pagina);
}

await bloco('51f toque duplo na pergunta de tirar: "Voltar" e depois "Tirar" não apagam o ponto nem fecham o painel com 900 digitado (exemplo v29, 375x667, 402x714 e 1180x820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await abrirVistaDoV29(pagina);
  const id = (await pontoDeAgua(pagina))?.id;
  confere(id !== undefined, '51f. o exemplo v29 tem o registro de água');
  for (const [largura, altura] of [
    [375, 667],
    [402, 714],
    [1180, 820],
  ]) {
    const rotulo = `51f ${largura}x${altura}`;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    // A aba "Planta" fica coberta pelo painel em 375: o projeto é exportado com o painel fechado (Esc). O número
    // digitado some com o painel, como deve; o ponto é aberto de novo para o resto do bloco.
    if ((await painelDaVista(pagina).count()) > 0) {
      await pagina.keyboard.press('Escape');
      await pagina.waitForTimeout(400);
    }
    const projetoAntesDaPergunta = await exportarProjeto(pagina);
    await tocarRegistroDoV29(pagina, id);
    await campoDoPainel(pagina, 'Altura do piso').click();
    await digitarNoTeclado(pagina, '900');
    // Desligar "Cima" (2 curvas) pergunta; toque duplo em "Voltar".
    await ladoNoPainel(pagina, 'Cima').click();
    await pagina.waitForTimeout(600);
    confere((await textoDoPainel(pagina)).includes('Tirar o caminho com 2 curvas?'), `${rotulo}. "Cima" pergunta`);
    await duploToqueNo(pagina, botaoDoPainel(pagina, 'Voltar'));
    await pagina.waitForTimeout(600);
    const faixa = pagina.locator(`svg.vista-da-parede g.tubulacao g[data-ponto="${id}"] polyline`);
    confere(
      (await pagina.locator(`svg.vista-da-parede g.ponto-da-parede[data-ponto="${id}"] circle`).count()) === 1,
      `${rotulo}. o toque duplo em "Voltar" não apaga o ponto`,
    );
    confere(
      (await painelDaVista(pagina).count()) === 1 && (await valorDoCampo(pagina, 'Altura do piso')) === '900',
      `${rotulo}. o toque duplo em "Voltar" deixa o painel aberto com o 900 (${(await textoDoPainel(pagina)).slice(0, 120)})`,
    );
    confere(
      (await faixa.count()) === 1 && (await faixa.getAttribute('points')).trim().split(/\s+/).length === 4,
      `${rotulo}. o toque duplo em "Voltar" mantém o caminho (quatro vértices)`,
    );
    // Fecha o painel (Esc; o 900 não foi gravado) e exporta: tem de ser o projeto de antes do toque duplo.
    await pagina.keyboard.press('Escape');
    await pagina.waitForTimeout(400);
    confere(
      isDeepStrictEqual(projetoAntesDaPergunta, await exportarProjeto(pagina)),
      `${rotulo}. o toque duplo em "Voltar" deixa o projeto exportado igual ao de antes (o 900 não foi gravado)`,
    );
    // Abre o ponto de novo para o resto do bloco.
    await tocarRegistroDoV29(pagina, id);
    await campoDoPainel(pagina, 'Altura do piso').click();
    await digitarNoTeclado(pagina, '900');
    // Desligar "Cima" de novo pergunta; toque duplo em "Tirar".
    await ladoNoPainel(pagina, 'Cima').click();
    await pagina.waitForTimeout(600);
    confere((await textoDoPainel(pagina)).includes('Tirar o caminho com 2 curvas?'), `${rotulo}. "Cima" pergunta de novo`);
    await duploToqueNo(pagina, botaoDoPainel(pagina, 'Tirar'));
    await pagina.waitForTimeout(600);
    confere(
      (await painelDaVista(pagina).count()) === 1 && (await valorDoCampo(pagina, 'Altura do piso')) === '900',
      `${rotulo}. o toque duplo em "Tirar" não fecha o painel nem perde o 900 (${(await textoDoPainel(pagina)).slice(0, 120)})`,
    );
    confere(
      (await pagina.locator(`svg.vista-da-parede g.ponto-da-parede[data-ponto="${id}"] circle`).count()) === 1,
      `${rotulo}. o toque duplo em "Tirar" não apaga o ponto`,
    );
    confere((await faixa.count()) === 0, `${rotulo}. "Tirar" tira o caminho: a faixa some`);
    // Volta ao registro com o caminho, sem alterar o projeto para a próxima medida.
    await botaoDaVista(pagina, 'Desfazer').click();
    await pagina.waitForTimeout(400);
  }
});

await bloco('51d ponto novo: sem a seção da tubulação; depois do "Confirmar", o ponto gravado mostra a seção com os quatro lados', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Ponto novo sem tubulação');
  await abrirSalaDeBaixo(pagina, { travada: true });
  await armarTipo(pagina, 'Registro de água');
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  confere(!(await textoDoPainel(pagina)).includes(SECAO_DA_TUBULACAO), '51d. o ponto novo não mostra "A tubulação passa por:"');
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '1230');
  confere(
    (await painelDaVista(pagina).locator('.tubulacao-do-ponto').count()) === 0,
    '51d. o ponto novo não tem a seção da tubulação',
  );
  confere((await botaoDoPainel(pagina, 'Cancelar').count()) === 1, '51d. o rodapé do ponto novo diz "Cancelar"');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '1100');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '51d. "Confirmar" grava o ponto e fecha o painel');
  await pagina.waitForTimeout(300);
  await tocarNaVista(pagina, 1230, 1100);
  await esperarPainel(pagina);
  confere((await textoDoPainel(pagina)).includes(SECAO_DA_TUBULACAO), '51d. depois do "Confirmar", o ponto gravado mostra a seção');
  confere(
    (await painelDaVista(pagina).locator('.lados-da-tubulacao button').count()) === 4,
    '51d. o ponto gravado tem os quatro lados',
  );
});

await bloco('51e registro gravado no celular: o painel inteiro na janela, os quatro lados numa linha com 44 px ou mais, a legenda sem cobrir a folha (402 x 714, 375 x 667 e 1180 x 820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Tubulação no celular');
  await registroDeAguaGravado(pagina);
  await tocarNaVista(pagina, 1230, 1100);
  await esperarPainel(pagina);
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(300);
  await ladoNoPainel(pagina, 'Baixo').click();
  await pagina.waitForTimeout(300);
  for (const [largura, altura] of [
    [402, 714],
    [375, 667],
    [1180, 820],
  ]) {
    const rotulo = `51e ${largura}x${altura}`;
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(600);
    if ((await painelDaVista(pagina).count()) === 0) {
      await tocarNaVista(pagina, 1230, 1100);
      await esperarPainel(pagina);
    }
    await conferirCabeNaTela(pagina, rotulo);
    const medidas = await pagina.evaluate(() => {
      const painel = document.querySelector('section.painel-croqui')?.getBoundingClientRect();
      const folha = document.querySelector('.folha-caixa')?.getBoundingClientRect();
      const legenda = document.querySelector('section.vista-parede p.legenda-da-tubulacao')?.getBoundingClientRect();
      const contador = document.querySelector('section.vista-parede .contador-medidas')?.getBoundingClientRect();
      const lados = [...document.querySelectorAll('.lados-da-tubulacao button')].map((b) => b.getBoundingClientRect());
      const cabe = (r) => r && r.left >= -1 && r.top >= -1 && r.right <= innerWidth + 1 && r.bottom <= innerHeight + 1;
      const cruza = (a, b) => a && b && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
      return {
        painelCabe: cabe(painel),
        semRolagemLateral: document.documentElement.scrollWidth <= innerWidth,
        ladosNumaLinha: lados.length === 4 && lados.every((r) => Math.abs(r.top - lados[0].top) <= 1),
        ladosMinimo: lados.length ? Math.min(...lados.map((r) => r.height)) : 0,
        textoCabe: [...document.querySelectorAll('.lados-da-tubulacao button')].every((b) => b.scrollWidth <= b.clientWidth),
        ladosCabem: lados.length === 4 && lados.every((r) => r.left >= -1 && r.right <= innerWidth + 1),
        legendaSemCobrirFolha: Boolean(legenda && folha && legenda.top >= folha.bottom - 1),
        legendaSemContador: !cruza(legenda, contador),
      };
    });
    confere(medidas.painelCabe, `${rotulo}: o painel inteiro na janela`);
    confere(medidas.semRolagemLateral, `${rotulo}: sem rolagem lateral`);
    confere(medidas.ladosNumaLinha, `${rotulo}: os quatro lados numa linha`);
    confere(medidas.ladosMinimo >= 44 && medidas.ladosCabem, `${rotulo}: os quatro lados com 44 px ou mais e dentro da janela (${medidas.ladosMinimo.toFixed(1)} px)`);
    confere(medidas.textoCabe, `${rotulo}: o nome de cada lado cabe no botão`);
    for (const nome of ['Fechar', 'Apagar', 'Confirmar']) {
      const caixa = await botaoDoPainel(pagina, nome).boundingBox();
      confere(
        caixa !== null && caixa.x >= -1 && caixa.y >= -1 && caixa.x + caixa.width <= largura + 1 && caixa.y + caixa.height <= altura + 1,
        `${rotulo}: "${nome}" inteiro na janela`,
      );
    }
    confere(medidas.legendaSemCobrirFolha, `${rotulo}: a legenda fica embaixo da folha, sem cobri-la`);
    confere(medidas.legendaSemContador, `${rotulo}: a legenda não cobre o contador`);
    await capturar(pagina, `parede-51-${largura}.png`);
  }
}, { escala: 2 });

// ---- Legenda nos outros dois estados (Q3d, item 4): sem ponto, não há legenda; com tomada com altura e sem caminho,
// a frase "Sem faixa…". ----
const LEGENDA_SEM_FAIXA_51 = 'Sem faixa não quer dizer que está livre.';

await bloco('51 legenda: sem ponto não há legenda; tomada com altura e sem caminho mostra a frase "Sem faixa…"', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Legenda sem faixa');
  await abrirSalaDeBaixo(pagina, { travada: true });
  confere(
    (await pagina.locator('section.vista-parede p.legenda-da-tubulacao').count()) === 0,
    '51. legenda. parede sem ponto: a vista não tem legenda',
  );
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '1230');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '1100');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '51. legenda. "Confirmar" grava a tomada com altura');
  await pagina.waitForTimeout(300);
  confere(
    (await pagina.locator('section.vista-parede p.legenda-da-tubulacao').innerText()) === LEGENDA_SEM_FAIXA_51,
    '51. legenda. tomada com altura e sem caminho: a frase "Sem faixa não quer dizer que está livre."',
  );
});

// ---- Bloco 51g (Q3d, item 4): o registro no celular (375 x 667 e 402 x 714), com "Cima" e "Baixo", e um ponto sem
// altura com "Baixo" (sem rolar a seção, a linha e a frase). ----
const SEM_ALTURA_51 = 'Sem a altura do ponto, a tubulação não é desenhada.';
const TELAS_51G = [
  [375, 667],
  [402, 714],
];

async function corpo51g(contexto, erros, largura, altura) {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setViewportSize({ width: largura, height: altura });
  await pagina.waitForTimeout(300);
  const rotulo = `51g ${largura}x${altura}`;
  await novoProjeto(pagina, `Tubulação no celular ${largura}`);
  await registroDeAguaGravado(pagina);
  await tocarNaVista(pagina, 1230, 1100);
  await esperarPainel(pagina);
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(300);
  await ladoNoPainel(pagina, 'Baixo').click();
  await pagina.waitForTimeout(300);
  await botaoDoPainel(pagina, 'Fechar').click();
  confere(await painelSumiu(pagina), `${rotulo}. "Fechar" fecha o painel`);
  await pagina.waitForTimeout(400);
  const idRegistro = (await pontoDeAgua(pagina)).id;
  const caixas = await caixasDasFaixas(pagina, idRegistro);
  const folha = await pagina.evaluate(() => {
    const r = document.querySelector('.folha-caixa')?.getBoundingClientRect();
    return r ? { l: r.left, t: r.top, r: r.right, b: r.bottom } : null;
  });
  confere(caixas.length === 2, `${rotulo}. duas faixas, uma por lado (${caixas.length})`);
  confere(
    caixas.every((c) => c.bottom - c.top > 0),
    `${rotulo}. as duas faixas têm altura (${JSON.stringify(caixas.map((c) => [c.top, c.bottom]))})`,
  );
  confere(
    folha !== null &&
      caixas.every((c) => c.left >= folha.l - 1 && c.right <= folha.r + 1 && c.top >= folha.t - 1 && c.bottom <= folha.b + 1),
    `${rotulo}. as duas faixas dentro da folha (${JSON.stringify(caixas)}; folha ${JSON.stringify(folha)})`,
  );
  confere(
    (await pagina.locator('section.vista-parede p.legenda-da-tubulacao').innerText()) === LEGENDA_COM_FAIXA_51,
    `${rotulo}. a legenda com faixa aparece`,
  );
  // A captura é da própria vista (o `svg`): depois de "Fechar" a folha fica embaixo da tela, e a página inteira não mostra as faixas.
  await pagina
    .locator('svg.vista-da-parede')
    .screenshot({ path: join(CAPTURAS, `parede-51g-${largura}.png`) })
    .catch((erro) => confere(false, `captura parede-51g-${largura}.png falhou: ${erro.message}`));

  // Um ponto sem altura: a tomada nasce sem altura (Confirmar sem digitar a altura).
  await armarTipo(pagina, 'Tomada baixa');
  await tocarNaVista(pagina, 2600, 500);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '2600');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), `${rotulo}. "Confirmar" grava a tomada sem altura`);
  await pagina.waitForTimeout(400);
  const projetoSem = await exportarProjeto(pagina);
  const [idSem] = Object.entries(projetoSem.pontos ?? {}).find(([, p]) => p.tipo === 'tomada_baixa' && p.altura == null) ?? [];
  confere(idSem !== undefined, `${rotulo}. a tomada gravada não tem altura`);
  // Abre com o teclado (o campo da altura está em edição), como um ponto sem altura.
  const [xSem, ySem] = await centroDoPonto(pagina, idSem);
  await tocarPx(pagina, xSem, ySem);
  await esperarPainel(pagina);
  await pagina.waitForTimeout(300);
  confere(
    (await pagina.getByRole('group', { name: 'Teclado da medida' }).count()) === 1,
    `${rotulo}. o ponto sem altura abre com o teclado`,
  );
  // Liga três lados (Cima, Esquerda, Direita) e só então rola o miolo até a seção; "Baixo", o quarto, é o medido: com
  // três caminhos o miolo rola de verdade (rolagemAntes > 0), e ligar "Baixo" não pode mudar essa rolagem.
  for (const lado of ['Cima', 'Esquerda', 'Direita']) {
    await ladoNoPainel(pagina, lado).click();
    await pagina.waitForTimeout(300);
  }
  await pagina.evaluate(() => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    if (miolo) miolo.scrollTop = miolo.scrollHeight;
  });
  await pagina.waitForTimeout(200);
  const secaoNaVista = await pagina.evaluate(() => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    const secao = document.querySelector('section.painel-croqui .tubulacao-do-ponto');
    if (!miolo || !secao) return false;
    const m = miolo.getBoundingClientRect();
    const s = secao.getBoundingClientRect();
    return s.top >= m.top - 1 && s.bottom <= m.bottom + 1;
  });
  confere(secaoNaVista, `${rotulo}. a seção da tubulação fica à vista no miolo, depois de rolar`);
  const rolagemAntes = await pagina.evaluate(() => document.querySelector('section.painel-croqui .painel-miolo').scrollTop);
  confere(rolagemAntes > 0, `${rotulo}. com três lados ligados o miolo rola (rolagemAntes = ${rolagemAntes})`);
  await ladoNoPainel(pagina, 'Baixo').click();
  await pagina.waitForTimeout(400);
  const rolagemDepois = await pagina.evaluate(() => document.querySelector('section.painel-croqui .painel-miolo').scrollTop);
  confere(
    Math.abs(rolagemDepois - rolagemAntes) <= 1,
    `${rotulo}. "Baixo" não muda a rolagem do miolo (${rolagemAntes} para ${rolagemDepois})`,
  );
  confere(
    (await linhasDaTubulacao(pagina)).includes('Baixo: desce até o piso'),
    `${rotulo}. a linha "Baixo: desce até o piso" aparece (${JSON.stringify(await linhasDaTubulacao(pagina))})`,
  );
  confere((await textoDoPainel(pagina)).includes(SEM_ALTURA_51), `${rotulo}. a frase "${SEM_ALTURA_51}" aparece`);
}

for (const [largura, altura] of TELAS_51G) {
  await bloco(
    `51g registro de água no celular ${largura} x ${altura}: "Cima" e "Baixo" com duas faixas na folha e a legenda; ponto sem altura com "Baixo" sem rolar e a frase SEM_ALTURA`,
    (contexto, erros) => corpo51g(contexto, erros, largura, altura),
    { escala: 2 },
  );
}

// ---- Bloco 52 (Q4b): "Faz curva" no painel do ponto gravado. Registro de água a 300 do canto esquerdo e 1100 do piso,
// na sala de 4000 x 3000 (a sala de baixo, com a largura travada). A vista de dentro: "Direita" vai para a direita.
const MEDIDA_INVALIDA_52 = 'A medida vai de 1 a 100000 mm.';
const PAUSA_52 = 600; // o toque duplo cai em 500 ms: uma pausa separa os toques de um passo para o outro

async function registroA300(pagina) {
  await abrirSalaDeBaixo(pagina, { travada: true });
  await armarTipo(pagina, 'Registro de água');
  await tocarNaVista(pagina, 1234, 500);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Do canto esquerdo').click();
  await digitarNoTeclado(pagina, '300');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '1100');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '52. "Confirmar" fecha o painel do ponto novo');
  await pagina.waitForTimeout(300);
}

// Abre o painel do registro gravado pelo círculo dele na vista; devolve o id.
async function abrirRegistro52(pagina) {
  const id = (await pontoDeAgua(pagina))?.id;
  const [x, y] = await pagina
    .locator(`svg.vista-da-parede g.ponto-da-parede[data-ponto="${id}"] circle`)
    .evaluate((c) => {
      const r = c.getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    });
  await tocarPx(pagina, x, y);
  await esperarPainel(pagina);
  return id;
}

// O caminho gravado, como texto por trecho: "cima 500", "inicio 800" ou "cima" (sem medida, até a borda).
async function caminhoDo52(pagina) {
  return ((await pontoDeAgua(pagina))?.cano ?? []).map((c) =>
    c.trechos.map((t) => (t.comprimento == null ? t.sentido : `${t.sentido} ${t.comprimento}`)),
  );
}

const botaoDoCaminho52 = (pagina, nome) => painelDaVista(pagina).getByRole('button', { name: nome, exact: true });
const valoresDeVira52 = (pagina) =>
  painelDaVista(pagina)
    .locator('button[aria-label^="Vira para "]')
    .evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')));

// Os passos do fluxo do 52: Cima, Faz curva, Direita, 500, Faz curva, Cima, 800, Confirmar. Devolve o id do registro.
async function fluxo52(pagina, rotulo) {
  await novoProjeto(pagina, `Faz curva ${rotulo}`);
  await registroA300(pagina);
  const id = await abrirRegistro52(pagina);
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await linhasDaTubulacao(pagina)).includes('Cima: sobe até o teto'),
    `${rotulo}. "Cima" liga: a linha "Cima: sobe até o teto" (${JSON.stringify(await linhasDaTubulacao(pagina))})`,
  );
  await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    JSON.stringify(await valoresDeVira52(pagina)) === JSON.stringify(['Vira para Esquerda', 'Vira para Direita']),
    `${rotulo}. "Faz curva" em trecho em pé oferece só Esquerda e Direita (${JSON.stringify(await valoresDeVira52(pagina))})`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Vira para Direita', exact: true }).click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await linhasDaTubulacao(pagina)).includes('Cima: sobe (medida?), vai para a direita até o canto direito'),
    `${rotulo}. depois de "Direita", a linha diz "sobe (medida?), vai para a direita até o canto direito" (${JSON.stringify(await linhasDaTubulacao(pagina))})`,
  );
  confere(
    (await pagina.locator('svg.vista-da-parede').textContent()).includes('curva: medida?'),
    `${rotulo}. a vista diz "curva: medida?"`,
  );
  confere(
    (await painelDaVista(pagina).locator('button.campo-medida.ativo span').innerText()) === 'Sobe (mm)',
    `${rotulo}. o trecho de subida abre com o teclado ("Sobe (mm)" ativo)`,
  );
  await digitarNoTeclado(pagina, '500');
  await pagina.waitForTimeout(PAUSA_52);
  await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    JSON.stringify(await valoresDeVira52(pagina)) === JSON.stringify(['Vira para Cima', 'Vira para Baixo']),
    `${rotulo}. a segunda curva oferece Cima e Baixo (${JSON.stringify(await valoresDeVira52(pagina))})`,
  );
  await painelDaVista(pagina).getByRole('button', { name: 'Vira para Cima', exact: true }).click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await painelDaVista(pagina).locator('button.campo-medida.ativo span').innerText()) === 'Vai para a direita (mm)',
    `${rotulo}. o trecho que ficou sem medida (Direita) abre com o teclado`,
  );
  await digitarNoTeclado(pagina, '800');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), `${rotulo}. "Confirmar" grava o 800 e fecha`);
  await pagina.waitForTimeout(300);
  return id;
}

await bloco('52 faz curva no painel: Cima, Faz curva, Direita, 500, Faz curva, Cima, 800, Confirmar; linhas, vista, exportado e Desfazer um passo de cada vez (1180 x 820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  const id = await fluxo52(pagina, '52');
  const projeto = await exportarProjeto(pagina);
  const parede = projeto.paredes[(await pontoDeAgua(pagina)).apoio.parede];
  // Pelo projeto: a medida de 800 é do trecho que vai para a direita, do lado que a parede dá.
  const sentidoDaDireita = parede.inicio.x > parede.fim.x ? 'fim' : 'inicio';
  confere(
    JSON.stringify(await caminhoDo52(pagina)) === JSON.stringify([['cima 500', `${sentidoDaDireita} 800`, 'cima']]),
    `52. exportado: cima 500, ${sentidoDaDireita} 800, cima (${JSON.stringify(await caminhoDo52(pagina))})`,
  );
  // A polyline: quatro vértices, o ponto (300, 1100), a curva a 1600 do piso, a curva a 1100 do canto esquerdo, e o teto.
  // O teto é a altura da parede no projeto (`parede.altura`): o último vértice cai nele, na mesma x da curva de 1100.
  const teto = parede.altura;
  const [p0, p1, p2, p3] = await Promise.all([
    naVistaExata(pagina, 300, 1100),
    naVistaExata(pagina, 300, 1600),
    naVistaExata(pagina, 1100, 1600),
    naVistaExata(pagina, 1100, teto),
  ]);
  const vertices = (await verticesDaFaixa(pagina, id))[0] ?? [];
  confere(vertices.length === 4, `52. a polyline tem quatro vértices (${vertices.length})`);
  confere(
    vertices.length === 4 && perto(vertices[0], p0) && perto(vertices[1], p1) && perto(vertices[2], p2) && perto(vertices[3], p3),
    `52. vértices: ponto e curvas nos lugares certos, e o último no teto de ${teto} mm (${JSON.stringify(vertices)})`,
  );
  // Reabrindo o registro: as duas notas de curva, sem alerta.
  await abrirRegistro52(pagina);
  const textoDasNotas = await painelDaVista(pagina).locator('p.nota-da-curva:not(.escondida)').allInnerTexts();
  confere(
    textoDasNotas.includes('curva a 1600 mm do piso') && textoDasNotas.includes('curva a 1100 mm do canto esquerdo'),
    `52. as notas: "curva a 1600 mm do piso" e "curva a 1100 mm do canto esquerdo" (${JSON.stringify(textoDasNotas)})`,
  );
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  // "Desfazer" um passo de cada vez: 800, curva 2, 500, curva 1, Cima.
  const passos = [
    [['cima 500', `${sentidoDaDireita}`, 'cima']],
    [['cima 500', sentidoDaDireita]],
    [['cima', sentidoDaDireita]],
    [['cima']],
    [],
  ];
  for (const [i, esperado] of passos.entries()) {
    await botaoDaVista(pagina, 'Desfazer').click();
    await pagina.waitForTimeout(300);
    confere(
      JSON.stringify(await caminhoDo52(pagina)) === JSON.stringify(esperado),
      `52. "Desfazer" ${i + 1}: ${JSON.stringify(esperado)} (${JSON.stringify(await caminhoDo52(pagina))})`,
    );
  }
}, { escala: 2 });

// ---- Blocos 52b a 52e (Q4b). Mesma sala e registro do 52 (registro a 300 do canto esquerdo e 1100 do piso).
// Atenção: `exportarProjeto` troca para a aba Planta, por isso o caminho só se lê com o painel fechado.
const PASSA_52C = 'A curva ficaria a 3100 mm do piso e a altura da parede, 2700 mm, ainda não foi conferida. Meça a altura.';
const AMBAR_52 = 'rgb(138, 75, 0)';

// O lado da direita da parede (`fim` ou `inicio`), lido com o painel fechado.
async function sentidoDaDireita52(pagina) {
  const projeto = await exportarProjeto(pagina);
  const parede = projeto.paredes[(await pontoDeAgua(pagina)).apoio.parede];
  return parede.inicio.x > parede.fim.x ? 'fim' : 'inicio';
}

// Fecha o painel com Esc (sem número digitado, nada se perde), lê o caminho gravado e reabre o registro.
async function caminhoFechado52(pagina) {
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(400);
  const caminho = await caminhoDo52(pagina);
  await abrirRegistro52(pagina);
  return caminho;
}

// Os botões de medida dos trechos que terminam em curva, no caminho "Cima" (0 é o primeiro trecho).
const botaoDoTrecho52 = (pagina, n) => painelDaVista(pagina).locator('.caminho-do-lado[data-lado="cima"] button.campo-medida').nth(n);
const valorDoAtivo52 = (pagina) => painelDaVista(pagina).locator('button.campo-medida.ativo strong').innerText().catch(() => '');
const apagarDigito52 = (pagina) =>
  pagina.getByRole('group', { name: 'Teclado da medida' }).getByRole('button', { name: 'Apagar dígito', exact: true }).click();

async function cimaLiga52(pagina) {
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
}

// "Faz curva" no caminho Cima e "Vira para {lado}"; o trecho que ficou sem medida abre com o teclado.
async function curvaPara52(pagina, lado) {
  await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  await painelDaVista(pagina).getByRole('button', { name: `Vira para ${lado}`, exact: true }).click();
  await pagina.waitForTimeout(PAUSA_52);
}

await bloco('52b faz curva: quatro curvas escondem "Faz curva"; "Tirar curva" tira a última; apagar o número grava sem medida; 0 não grava; 600 com a altura; "Cima" com 700 digitado pergunta e "Voltar" traz o 700; a altura com 900 continua (1180 x 820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52b');
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  // (a) quatro curvas: cima 500, direita 800, cima 500, direita, cima. Com quatro, "Faz curva" some.
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '500');
  await curvaPara52(pagina, 'Cima');
  await digitarNoTeclado(pagina, '800');
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '500');
  await curvaPara52(pagina, 'Cima');
  confere(
    (await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').count()) === 0,
    '52b. com quatro curvas, "Faz curva" some',
  );
  await botaoDoCaminho52(pagina, 'Tirar curva do caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').count()) === 1,
    '52b. com três curvas, "Faz curva" volta',
  );
  let caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima 500', `${S} 800`, 'cima 500', S]]),
    `52b. "Tirar curva" tira a última e o novo último vai até a borda (${JSON.stringify(caminho)})`,
  );
  // (b) apagar o número do primeiro trecho e tocar no segundo: o trecho grava sem medida.
  await botaoDoTrecho52(pagina, 0).click();
  await pagina.waitForTimeout(PAUSA_52);
  for (let i = 0; i < 3; i++) await apagarDigito52(pagina);
  await botaoDoTrecho52(pagina, 1).click();
  await pagina.waitForTimeout(PAUSA_52);
  caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima', `${S} 800`, 'cima 500', S]]),
    `52b. apagar o número grava o trecho sem medida (${JSON.stringify(caminho)})`,
  );
  // (c) 0 com "Faz curva": não grava, mostra a frase, fica com o 0.
  await botaoDoTrecho52(pagina, 1).click();
  await pagina.waitForTimeout(PAUSA_52);
  for (let i = 0; i < 3; i++) await apagarDigito52(pagina);
  await digitarNoTeclado(pagina, '0');
  await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await erroDoPainel(pagina)).includes(MEDIDA_INVALIDA_52),
    `52b. 0 com "Faz curva" mostra "${MEDIDA_INVALIDA_52}" (${JSON.stringify(await erroDoPainel(pagina))})`,
  );
  confere((await valorDoAtivo52(pagina)) === '0', `52b. o trecho fica com o 0 (${await valorDoAtivo52(pagina)})`);
  caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima', `${S} 800`, 'cima 500', S]]),
    `52b. o 0 não grava (${JSON.stringify(caminho)})`,
  );
  // (d) 600 no trecho e toque no campo "Altura do piso": grava o 600 e abre a altura.
  await botaoDoTrecho52(pagina, 1).click();
  await pagina.waitForTimeout(PAUSA_52);
  for (let i = 0; i < 3; i++) await apagarDigito52(pagina);
  await digitarNoTeclado(pagina, '600');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere((await campoAtivo(pagina)).includes('Altura'), `52b. a altura abre (ativo: "${await campoAtivo(pagina)}")`);
  caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima', `${S} 600`, 'cima 500', S]]),
    `52b. tocar na altura grava o 600 (${JSON.stringify(caminho)})`,
  );
  // (e) 700 no primeiro trecho, "Cima" pergunta; "Voltar" traz o 700 de volta.
  await botaoDoTrecho52(pagina, 0).click();
  await pagina.waitForTimeout(PAUSA_52);
  await digitarNoTeclado(pagina, '700');
  await ladoNoPainel(pagina, 'Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere((await textoDoPainel(pagina)).includes('Tirar o caminho com'), '52b. "Cima" com 700 digitado pergunta');
  await botaoDoPainel(pagina, 'Voltar').click();
  // A pausa de 52: o toque na altura, dentro dos 500 ms depois de "Voltar", é ignorado de propósito.
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await valorDoAtivo52(pagina)) === '700' && (await campoAtivo(pagina)).startsWith('Sobe'),
    `52b. "Voltar" traz o 700 de volta no trecho de cima (${await valorDoAtivo52(pagina)}, ${await campoAtivo(pagina)})`,
  );
  // (f) o toque na altura grava o 700 do trecho aberto (com a escolha "Voltar" já feita); ali o 900 digitado na altura
  // continua no campo depois de um "Faz curva".
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '900');
  await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    (await valorDoCampo(pagina, 'Altura do piso')) === '900',
    `52b. o 900 da altura continua depois de um trecho gravado (${await valorDoCampo(pagina, 'Altura do piso')})`,
  );
});

await bloco('52c subida de 2000 num ponto a 1100: a frase de "passa" em alerta, em âmbar, na vista (1180 x 820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52c');
  await registroA300(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '2000');
  await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
  await pagina.waitForTimeout(PAUSA_52);
  const alerta = painelDaVista(pagina).locator('p.nota-da-curva.alerta:not(.escondida)');
  confere(
    (await alerta.count()) === 1 && (await alerta.getAttribute('role')) === 'status',
    '52c. a frase de "passa" é um alerta com role status',
  );
  const frase = await alerta.innerText();
  confere(frase === PASSA_52C, `52c. a frase de "passa" (${JSON.stringify(frase)})`);
  const cor = await alerta.evaluate((e) => getComputedStyle(e).color);
  confere(cor === AMBAR_52, `52c. a frase está em âmbar (${cor})`);
  const naVistaAmbar = await pagina
    .locator('svg.vista-da-parede')
    .evaluate((svg, ambar) => [...svg.querySelectorAll('*')].some((e) => {
      const c = getComputedStyle(e);
      return [c.fill, c.stroke, c.color].includes(ambar);
    }), AMBAR_52);
  confere(naVistaAmbar, '52c. a vista tem o âmbar do alerta');
});

// 52d: toque duplo no painel do caminho. Um registro novo, "Cima" ligado.
async function cenario52d(pagina, rotulo) {
  await novoProjeto(pagina, `Faz curva ${rotulo}`);
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  // (1) dois toques em "Faz curva": a escolha fica aberta.
  await duploToqueNo(pagina, botaoDoCaminho52(pagina, 'Faz curva no caminho Cima'));
  await pagina.waitForTimeout(PAUSA_52);
  confere(
    JSON.stringify(await valoresDeVira52(pagina)) === JSON.stringify(['Vira para Esquerda', 'Vira para Direita']),
    `${rotulo}. dois toques em "Faz curva" deixam a escolha aberta (${JSON.stringify(await valoresDeVira52(pagina))})`,
  );
  // (2) dois toques em "Vira para Direita": uma curva só, nenhum dígito no trecho aberto.
  await duploToqueNo(pagina, painelDaVista(pagina).getByRole('button', { name: 'Vira para Direita', exact: true }));
  await pagina.waitForTimeout(PAUSA_52);
  const digitos = await valorDoAtivo52(pagina);
  confere(!/\d/.test(digitos), `${rotulo}. nenhum dígito no trecho aberto ("${digitos}")`);
  let caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima', S]]),
    `${rotulo}. dois toques em "Direita" criam uma curva só (${JSON.stringify(caminho)})`,
  );
  // (3) dois toques em "Tirar curva": tira uma só. Antes, uma segunda curva com medida (cima 500, direita 800, cima).
  await botaoDoTrecho52(pagina, 0).click();
  await pagina.waitForTimeout(PAUSA_52);
  await digitarNoTeclado(pagina, '500');
  await curvaPara52(pagina, 'Cima');
  await digitarNoTeclado(pagina, '800');
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), `${rotulo}. "Confirmar" grava o 800`);
  await pagina.waitForTimeout(300);
  await abrirRegistro52(pagina);
  await duploToqueNo(pagina, botaoDoCaminho52(pagina, 'Tirar curva do caminho Cima'));
  await pagina.waitForTimeout(PAUSA_52);
  caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima 500', S]]),
    `${rotulo}. dois toques em "Tirar curva" tiram uma só (${JSON.stringify(caminho)})`,
  );
}

await bloco('52d toque duplo no painel do caminho: "Faz curva", "Vira para Direita" e "Tirar curva" (375 x 667 e 1180 x 820)', async (contexto, erros) => {
  for (const [largura, altura] of [
    [375, 667],
    [1180, 820],
  ]) {
    const pagina = await paginaNova(contexto, erros);
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    await cenario52d(pagina, `52d ${largura}x${altura}`);
  }
});

// 52e: o celular. Com o trecho aberto, o botão e o teclado à vista no miolo; depois, o fluxo do 52 inteiro.
const MEDIDAS_52E = () => {
  const miolo = document.querySelector('section.painel-croqui .painel-miolo');
  const trecho = document.querySelector('section.painel-croqui .trecho-em-edicao');
  const teclado = document.querySelector('section.painel-croqui .teclado-compacto');
  if (!miolo || !trecho || !teclado) return null;
  const m = miolo.getBoundingClientRect();
  const dentro = (el) => {
    const b = el.getBoundingClientRect();
    return b.top >= m.top - 1 && b.bottom <= m.bottom + 1 && b.left >= m.left - 1 && b.right <= m.right + 1;
  };
  const botoes = [...trecho.querySelectorAll('button')];
  // "Faz curva" e "Tirar curva" do caminho (a linha do caminho), inteiros no miolo com o trecho aberto.
  const acoes = [...document.querySelectorAll('section.painel-croqui .caminho-do-lado[data-lado="cima"] .acoes-do-caminho button')];
  return {
    dentro: dentro(trecho) && dentro(teclado),
    acoesDentro: acoes.length === 2 && acoes.every(dentro),
    semAteOCentro: !miolo.innerText.includes('Até o centro do ponto'),
    semRolagemLateral: miolo.scrollWidth <= miolo.clientWidth + 1,
    botoes: botoes.length,
    pequenos: botoes.filter((b) => {
      const r = b.getBoundingClientRect();
      return r.width < 44 || r.height < 44;
    }).length,
  };
};

// O caminho reto de "Cima": a linha do caminho (o texto) e "Faz curva" na mesma linha, dentro do painel.
const LINHA_RETA_52E = () => {
  const linha = document.querySelector('section.painel-croqui .caminho-do-lado[data-lado="cima"] .linha-do-caminho');
  const miolo = document.querySelector('section.painel-croqui .painel-miolo');
  if (!linha || !miolo) return null;
  const texto = linha.querySelector('p');
  const faz = [...linha.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Faz curva');
  if (!texto || !faz) return null;
  const rt = texto.getBoundingClientRect();
  const rf = faz.getBoundingClientRect();
  const m = miolo.getBoundingClientRect();
  return {
    texto: texto.innerText,
    mesmaLinha: rt.top < rf.bottom && rf.top < rt.bottom,
    dentro: rf.right <= m.right + 1 && rf.left >= m.left - 1,
  };
};

await bloco('52e celular (375 x 667 e 402 x 714): o trecho aberto e o teclado à vista no miolo, botões de 44 px; o fluxo do 52 inteiro; capturas parede-52-375, -402 e -1180 (escala 2)', async (contexto, erros) => {
  for (const [largura, altura] of [
    [375, 667],
    [402, 714],
  ]) {
    const rotulo = `52e ${largura}x${altura}`;
    // (a) um trecho aberto (cima, sem medida) com o teclado.
    let pagina = await paginaNova(contexto, erros);
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    await novoProjeto(pagina, `Faz curva 52e ${largura}`);
    await registroA300(pagina);
    await abrirRegistro52(pagina);
    await cimaLiga52(pagina);
    // Caminho reto: o texto e "Faz curva" na mesma linha (o mesmo trecho de linha, sem quebra).
    const reta = await pagina.evaluate(LINHA_RETA_52E);
    confere(
      !!reta && reta.mesmaLinha && reta.dentro,
      `${rotulo}. caminho reto: o texto e "Faz curva" na mesma linha, dentro do painel (${JSON.stringify(reta)})`,
    );
    await botaoDoCaminho52(pagina, 'Faz curva no caminho Cima').click();
    await pagina.waitForTimeout(PAUSA_52);
    await painelDaVista(pagina).getByRole('button', { name: 'Vira para Direita', exact: true }).click();
    await pagina.waitForTimeout(PAUSA_52);
    const medidas = await pagina.evaluate(MEDIDAS_52E);
    confere(
      !!medidas &&
        medidas.dentro &&
        medidas.acoesDentro &&
        medidas.semAteOCentro &&
        medidas.semRolagemLateral &&
        medidas.botoes > 0 &&
        medidas.pequenos === 0,
      `${rotulo}. o trecho aberto, o teclado e "Faz curva" e "Tirar curva" inteiros no miolo, sem a frase "Até o centro", sem rolagem lateral e com 44 px (${JSON.stringify(medidas)})`,
    );
    await pagina.screenshot({ path: join(CAPTURAS, `parede-52-${largura}.png`) });
    await pagina.close();
    // (b) o fluxo do 52 inteiro, pelo celular.
    pagina = await paginaNova(contexto, erros);
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    await fluxo52(pagina, rotulo);
    const S = await sentidoDaDireita52(pagina);
    confere(
      JSON.stringify(await caminhoDo52(pagina)) === JSON.stringify([['cima 500', `${S} 800`, 'cima']]),
      `${rotulo}. o fluxo do 52 exportado (${JSON.stringify(await caminhoDo52(pagina))})`,
    );
    if (largura === 402) {
      await pagina.setViewportSize({ width: 1180, height: 820 });
      await pagina.waitForTimeout(400);
      await pagina.screenshot({ path: join(CAPTURAS, 'parede-52-1180.png') });
    }
  }
}, { escala: 2 });

// ---- Blocos 52b (f) a 52k (Q4f): testes das correções do Q4 (Q4e). Mesma sala e registro do 52. Nomes com sufixo Q4f.
const pausaQ4f = (pagina, ms = PAUSA_52) => pagina.waitForTimeout(ms);
const botaoDoTrechoQ4f = (pagina, lado, n) =>
  painelDaVista(pagina).locator(`.caminho-do-lado[data-lado="${lado}"] button.campo-medida`).nth(n);
const notasQ4f = (pagina, lado) =>
  painelDaVista(pagina).locator(`.caminho-do-lado[data-lado="${lado}"] p.nota-da-curva:not(.escondida)`).allInnerTexts();
const centroQ4f = async (locator) => {
  await locator.scrollIntoViewIfNeeded();
  const c = await locator.boundingBox();
  return [c.x + c.width / 2, c.y + c.height / 2];
};
const limparQ4f = async (pagina) => {
  for (let i = 0; i < 6; i++) await pagina.keyboard.press('Backspace');
};
// Tira o foco do botão tocado, para a tecla Enter não virar um clique nele.
const soltarFocoQ4f = (pagina) => pagina.evaluate(() => document.activeElement?.blur());
const caminhoDoLadoQ4f = async (pagina, lado) => {
  const todos = await caminhoDo52(pagina);
  return todos.find((c) => c[0]?.startsWith(lado)) ?? [];
};
const vira = (pagina, lado) => painelDaVista(pagina).getByRole('button', { name: `Vira para ${lado}`, exact: true });
const tirarDo = (pagina, lado) => botaoDoCaminho52(pagina, `Tirar curva do caminho ${lado}`);
const faz = (pagina, lado) => botaoDoCaminho52(pagina, `Faz curva no caminho ${lado}`);
const ERRO_MIOLO_Q4f = () => {
  const miolo = document.querySelector('section.painel-croqui .painel-miolo');
  const erro = document.querySelector('section.painel-croqui .painel-erro');
  if (!miolo || !erro) return null;
  const m = miolo.getBoundingClientRect();
  const e = erro.getBoundingClientRect();
  return {
    dentro: e.top >= m.top - 1 && e.bottom <= m.bottom + 1 && e.left >= m.left - 1 && e.right <= m.right + 1,
    texto: erro.innerText,
  };
};

// Toca `alvo` com o miolo rolado ao topo: a frase do 0 tem de ficar inteira no miolo, e o valor segue 0.
async function tocarComErroQ4f(pagina, rotulo, alvo) {
  const cabia = await painelDaVista(pagina).locator('.painel-miolo').evaluate((m) => {
    m.scrollTop = 0;
    return m.querySelector('.trecho-em-edicao button').getBoundingClientRect().bottom <= m.getBoundingClientRect().bottom;
  });
  confere(!cabia, `${rotulo}. com o miolo no topo, o trecho do 0 está fora da vista (senão a rolagem não é provada)`);
  // Pelo DOM: o `click` do Playwright rolaria o miolo sozinho até o alvo.
  await alvo.evaluate((el) => el.click());
  await pausaQ4f(pagina);
  const erro = await pagina.evaluate(ERRO_MIOLO_Q4f);
  confere(
    !!erro && erro.dentro && erro.texto.includes(MEDIDA_INVALIDA_52),
    `${rotulo}. a frase do 0 inteira no miolo (${JSON.stringify(erro)})`,
  );
  confere((await valorDoAtivo52(pagina)) === '0', `${rotulo}. o valor segue 0 (${await valorDoAtivo52(pagina)})`);
}

await bloco('52b (f) refazer: 900 na altura; trecho 0 com 700; "Faz curva" de Cima grava o 700, abre a escolha e a altura segue 900 sem gravar (1180 x 820)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52b f');
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await digitarNoTeclado(pagina, '900');
  await botaoDoTrechoQ4f(pagina, 'cima', 0).click();
  await pausaQ4f(pagina);
  await digitarNoTeclado(pagina, '700');
  await faz(pagina, 'Cima').click();
  await pausaQ4f(pagina);
  confere((await valorDoCampo(pagina, 'Altura do piso')) === '900', `52b (f). a altura segue 900 (${await valorDoCampo(pagina, 'Altura do piso')})`);
  confere((await valoresDeVira52(pagina)).length === 2, `52b (f). a escolha está aberta (${JSON.stringify(await valoresDeVira52(pagina))})`);
  const caminho = await caminhoFechado52(pagina);
  confere(JSON.stringify(caminho) === JSON.stringify([['cima 700', S]]), `52b (f). exportado: cima 700 (${JSON.stringify(caminho)})`);
  const ponto = await pontoDeAgua(pagina);
  confere(ponto.altura === 1100, `52b (f). a altura no projeto segue 1100 (${ponto.altura})`);
});

await bloco('52f teclado físico (1180 x 820): 1500 logo depois de "Vira para Direita" e Enter grava; 0 e Enter seguram com a frase; 700 e Esc descartam; 800 com Tab até "Faz curva" e Enter', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52f');
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  // (a) sem espera depois de "Vira para Direita": 1500 pelo teclado, e Enter depois de 600 ms.
  await faz(pagina, 'Cima').click();
  await pausaQ4f(pagina);
  await vira(pagina, 'Direita').click();
  await pagina.keyboard.type('1500');
  await pausaQ4f(pagina, 150);
  confere((await valorDoAtivo52(pagina)) === '1500', `52f (a). o campo tem 1500 (${await valorDoAtivo52(pagina)})`);
  await pausaQ4f(pagina, 600);
  await soltarFocoQ4f(pagina);
  await pagina.keyboard.press('Enter');
  await pausaQ4f(pagina);
  const a = await caminhoFechado52(pagina);
  confere(JSON.stringify(a) === JSON.stringify([['cima 1500', S]]), `52f (a). Enter grava 1500 (${JSON.stringify(a)})`);
  // (b) 0 e Enter: o painel segue aberto com a frase.
  await botaoDoTrechoQ4f(pagina, 'cima', 0).click();
  await pausaQ4f(pagina);
  await limparQ4f(pagina);
  await pagina.keyboard.type('0');
  await pausaQ4f(pagina, 600);
  await soltarFocoQ4f(pagina);
  await pagina.keyboard.press('Enter');
  await pausaQ4f(pagina);
  confere((await painelDaVista(pagina).count()) === 1, '52f (b). com 0 e Enter, o painel segue aberto');
  confere((await erroDoPainel(pagina)).includes(MEDIDA_INVALIDA_52), `52f (b). a frase do 0 aparece (${JSON.stringify(await erroDoPainel(pagina))})`);
  // (c) 700 e Esc: o painel fecha e o 700 não é gravado (Esc é Cancelar, que chama Fechar).
  await limparQ4f(pagina);
  await pagina.keyboard.type('700');
  await pagina.keyboard.press('Escape');
  await pausaQ4f(pagina);
  confere((await painelDaVista(pagina).count()) === 0, '52f (c). Esc fecha o painel');
  const c = await caminhoFechado52(pagina);
  confere(JSON.stringify(c) === JSON.stringify([['cima 1500', S]]), `52f (c). o 700 não foi gravado (${JSON.stringify(c)})`);
  // (d) 800 digitado, foco em "Faz curva" por Tab, Enter: grava o 800 e abre a escolha.
  await botaoDoTrechoQ4f(pagina, 'cima', 0).click();
  await pausaQ4f(pagina);
  await limparQ4f(pagina);
  await pagina.keyboard.type('800');
  let achou = false;
  for (let i = 0; i < 60 && !achou; i++) {
    await pagina.keyboard.press('Tab');
    achou = await pagina.evaluate(() => document.activeElement?.getAttribute('aria-label') === 'Faz curva no caminho Cima');
  }
  confere(achou, '52f (d). o Tab chega a "Faz curva"');
  await pagina.keyboard.press('Enter');
  await pausaQ4f(pagina);
  confere((await valoresDeVira52(pagina)).length === 2, `52f (d). o Enter abre a escolha (${JSON.stringify(await valoresDeVira52(pagina))})`);
  const d = await caminhoFechado52(pagina);
  confere(JSON.stringify(d) === JSON.stringify([['cima 800', S]]), `52f (d). o Enter grava o 800 (${JSON.stringify(d)})`);
});

await bloco('52g dois caminhos (1180 x 820): 650 no Cima e "Faz curva" do Baixo gravam o 650, abrem a escolha só no Baixo; cada nota no seu lado; 700 some só a do Cima; "Tirar curva" do Baixo e um "Desfazer" devolvem os dois', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52g');
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  // Baixo: ligar, "Faz curva", "Vira para Direita", 300 (desce 300).
  await ladoNoPainel(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  await faz(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  await vira(pagina, 'Direita').click();
  await pausaQ4f(pagina);
  await digitarNoTeclado(pagina, '300');
  // Cima: ligar (grava o 300), "Faz curva", "Vira para Direita", 650 (sobe 650).
  await ladoNoPainel(pagina, 'Cima').click();
  await pausaQ4f(pagina);
  await faz(pagina, 'Cima').click();
  await pausaQ4f(pagina);
  await vira(pagina, 'Direita').click();
  await pausaQ4f(pagina);
  await digitarNoTeclado(pagina, '650');
  // "Faz curva" do Baixo: grava o 650 do Cima e abre a escolha só no Baixo.
  await faz(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  const escolhaBaixo = await painelDaVista(pagina).locator('.caminho-do-lado[data-lado="baixo"] button[aria-label^="Vira para "]').count();
  const escolhaCima = await painelDaVista(pagina).locator('.caminho-do-lado[data-lado="cima"] button[aria-label^="Vira para "]').count();
  confere(escolhaBaixo === 2 && escolhaCima === 0, `52g. a escolha abre só no Baixo (${escolhaBaixo}, ${escolhaCima})`);
  const notasCima = await notasQ4f(pagina, 'cima');
  const notasBaixo = await notasQ4f(pagina, 'baixo');
  confere(
    JSON.stringify(notasCima) === JSON.stringify(['curva a 1750 mm do piso']) &&
      JSON.stringify(notasBaixo) === JSON.stringify(['curva a 800 mm do piso']),
    `52g. cada nota no seu lado (${JSON.stringify(notasCima)}, ${JSON.stringify(notasBaixo)})`,
  );
  const antes = await caminhoFechado52(pagina);
  // 700 digitado no Cima: a nota dele some; a do Baixo fica.
  await botaoDoTrechoQ4f(pagina, 'cima', 0).click();
  await pausaQ4f(pagina);
  await limparQ4f(pagina);
  await pagina.keyboard.type('700');
  await pausaQ4f(pagina, 150);
  confere((await notasQ4f(pagina, 'cima')).length === 0, `52g. com 700 digitado, a nota do Cima some (${JSON.stringify(await notasQ4f(pagina, 'cima'))})`);
  confere(
    JSON.stringify(await notasQ4f(pagina, 'baixo')) === JSON.stringify(['curva a 800 mm do piso']),
    `52g. a nota do Baixo fica (${JSON.stringify(await notasQ4f(pagina, 'baixo'))})`,
  );
  // "Tirar curva" do Baixo com 700 no Cima: grava os dois numa vez; um "Desfazer" devolve os dois.
  await tirarDo(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  const depois = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(depois.find((c) => c[0]?.startsWith('cima'))) === JSON.stringify(['cima 700', S]) &&
      JSON.stringify(depois.find((c) => c[0]?.startsWith('baixo'))) === JSON.stringify(['baixo']),
    `52g. "Tirar curva" do Baixo grava o 700 e tira a curva (${JSON.stringify(depois)})`,
  );
  await botaoDaVista(pagina, 'Desfazer').click();
  await pausaQ4f(pagina);
  const volta = await caminhoFechado52(pagina);
  confere(JSON.stringify(volta) === JSON.stringify(antes), `52g. um "Desfazer" devolve os dois (${JSON.stringify(volta)})`);
});

await bloco('52h número inválido (375 x 667, dois caminhos): 0 não grava; "Confirmar", outro lado, outro campo e outro trecho seguram com a frase inteira no miolo rolado ao topo', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setViewportSize({ width: 375, height: 667 });
  await pagina.waitForTimeout(400);
  await novoProjeto(pagina, 'Faz curva 52h');
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  // O caminho "Cima" com duas curvas fica em cima; o 0 vai no "Baixo", embaixo dele, fora da vista com o miolo no topo.
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '500');
  await curvaPara52(pagina, 'Cima');
  await digitarNoTeclado(pagina, '800');
  await ladoNoPainel(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  await faz(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  await vira(pagina, 'Direita').click();
  await pausaQ4f(pagina);
  await digitarNoTeclado(pagina, '0');
  await tocarComErroQ4f(pagina, '52h "Confirmar"', botaoDoPainel(pagina, 'Confirmar'));
  await tocarComErroQ4f(pagina, '52h outro lado', ladoNoPainel(pagina, 'Esquerda'));
  await tocarComErroQ4f(pagina, '52h outro campo', campoDoPainel(pagina, 'Altura do piso'));
  await tocarComErroQ4f(pagina, '52h outro trecho', botaoDoTrechoQ4f(pagina, 'cima', 0));
  const caminho = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(caminho) === JSON.stringify([['cima 500', `${S} 800`, 'cima'], ['baixo', S]]),
    `52h. nada do 0 foi gravado (${JSON.stringify(caminho)})`,
  );
});

await bloco('52i Tirar curva com número (1180 x 820): 700 no Sobe e tirar dá cima 700, direita; 900 no segundo e tirar dá cima 500, direita', async (contexto, erros) => {
  for (const caso of [
    { indice: 0, valor: '700', esperado: 'cima 700' },
    { indice: 1, valor: '900', esperado: 'cima 500' },
  ]) {
    const pagina = await paginaNova(contexto, erros);
    await fluxo52(pagina, `52i ${caso.valor}`);
    const S = await sentidoDaDireita52(pagina);
    await abrirRegistro52(pagina);
    await botaoDoTrechoQ4f(pagina, 'cima', caso.indice).click();
    await pausaQ4f(pagina);
    await limparQ4f(pagina);
    await digitarNoTeclado(pagina, caso.valor);
    await tirarDo(pagina, 'Cima').click();
    await pausaQ4f(pagina);
    const caminho = await caminhoFechado52(pagina);
    confere(
      JSON.stringify(caminho) === JSON.stringify([[caso.esperado, S]]),
      `52i. ${caso.valor} no trecho ${caso.indice} e "Tirar curva" dá ${caso.esperado}, ${S} (${JSON.stringify(caminho)})`,
    );
  }
});

// 52d completar: (a) toque duplo no trecho gravado, no mesmo lugar; (b) "Vira para Direita" e "Tirar curva" em menos de 500 ms;
// (c) "Vira para Direita" e o "7" em seguida (o primeiro dígito não se perde).
async function cenarioDuploQ4f(contexto, erros, largura, altura) {
  const rotulo = `52d completar ${largura}x${altura}`;
  const nova = async (nome) => {
    const pagina = await paginaNova(contexto, erros);
    await pagina.setViewportSize({ width: largura, height: altura });
    await pagina.waitForTimeout(400);
    if (nome) await novoProjeto(pagina, `${nome} ${rotulo}`);
    return pagina;
  };
  // (a) trecho com 500 gravado; dois cliques no mesmo lugar, guardado antes do primeiro.
  let pagina = await nova('Faz curva 52d a');
  await registroA300(pagina);
  const S = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '500');
  await campoDoPainel(pagina, 'Altura do piso').click();
  await pausaQ4f(pagina);
  const [x, y] = await centroQ4f(botaoDoTrechoQ4f(pagina, 'cima', 0));
  await pagina.mouse.click(x, y);
  await pagina.mouse.click(x, y);
  await pausaQ4f(pagina);
  confere((await valorDoAtivo52(pagina)) === '500', `${rotulo} (a). o valor continua 500 (${await valorDoAtivo52(pagina)})`);
  const a = await caminhoFechado52(pagina);
  confere(JSON.stringify(a) === JSON.stringify([['cima 500', S]]), `${rotulo} (a). exportado: cima 500 (${JSON.stringify(a)})`);
  // (b) "Vira para Direita" e, em menos de 500 ms, o centro de "Tirar curva": a curva fica.
  pagina = await nova() /* o fluxo52 cria o projeto */;
  await fluxo52(pagina, `${rotulo} b`);
  const Sb = await sentidoDaDireita52(pagina);
  await abrirRegistro52(pagina);
  await faz(pagina, 'Cima').click();
  await pausaQ4f(pagina);
  const t0 = await pagina.evaluate(() => performance.now());
  await vira(pagina, 'Direita').click();
  await pagina.waitForTimeout(100);
  const [tx, ty] = await centroQ4f(tirarDo(pagina, 'Cima'));
  await pagina.mouse.click(tx, ty);
  const t1 = await pagina.evaluate(() => performance.now());
  confere(t1 - t0 < 500, `${rotulo} (b). o "Tirar" caiu em ${(t1 - t0).toFixed(0)} ms (menos de 500)`);
  await pausaQ4f(pagina); // o Esc que fecha o painel também espera os 500 ms
  const b = await caminhoFechado52(pagina);
  confere(
    JSON.stringify(b) === JSON.stringify([['cima 500', `${Sb} 800`, 'cima', Sb]]),
    `${rotulo} (b). a curva continua: quatro trechos (${JSON.stringify(b)})`,
  );
  // (c) "Vira para Direita" e o "7" em seguida, fora de 30 px do primeiro toque.
  pagina = await nova();
  await fluxo52(pagina, `${rotulo} c`);
  await abrirRegistro52(pagina);
  await faz(pagina, 'Cima').click();
  await pausaQ4f(pagina);
  const [vx, vy] = await centroQ4f(vira(pagina, 'Direita'));
  const t2 = await pagina.evaluate(() => performance.now());
  await pagina.mouse.click(vx, vy);
  await pagina.waitForTimeout(100);
  const [sx, sy] = await centroQ4f(pagina.getByRole('group', { name: 'Teclado da medida' }).getByRole('button', { name: '7', exact: true }));
  const dist = Math.hypot(sx - vx, sy - vy);
  confere(dist > 30, `${rotulo} (c). o "7" está a ${dist.toFixed(0)} px do "Vira" (mais de 30)`);
  await pagina.mouse.click(sx, sy);
  const t3 = await pagina.evaluate(() => performance.now());
  confere(t3 - t2 < 500, `${rotulo} (c). o "7" caiu em ${(t3 - t2).toFixed(0)} ms (menos de 500)`);
  confere((await valorDoAtivo52(pagina)) === '7', `${rotulo} (c). o campo tem 7 (${await valorDoAtivo52(pagina)})`);
}

await bloco('52d completar: (a) trecho gravado com toque duplo no mesmo lugar; (b) "Vira para Direita" e "Tirar curva" em menos de 500 ms; (c) "Vira para Direita" e o "7" em seguida (375 x 667 e 1180 x 820)', async (contexto, erros) => {
  for (const [largura, altura] of [
    [375, 667],
    [1180, 820],
  ]) {
    await cenarioDuploQ4f(contexto, erros, largura, altura);
  }
});

await bloco('52j rodapé do ponto gravado (1180 x 820): "Fechar" depois de gravar um lado; "Cancelar" com 800 digitado num trecho; "Fechar" com o 800 gravado', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52j');
  await registroA300(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  confere(
    (await botaoDoPainel(pagina, 'Fechar').count()) === 1 && (await botaoDoPainel(pagina, 'Cancelar').count()) === 0,
    '52j. depois de gravar um lado, o rodapé diz "Fechar"',
  );
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '800');
  confere(
    (await botaoDoPainel(pagina, 'Cancelar').count()) === 1 && (await botaoDoPainel(pagina, 'Fechar').count()) === 0,
    '52j. com 800 digitado num trecho, o rodapé diz "Cancelar"',
  );
  await campoDoPainel(pagina, 'Altura do piso').click();
  await pausaQ4f(pagina);
  confere(
    (await botaoDoPainel(pagina, 'Fechar').count()) === 1 && (await botaoDoPainel(pagina, 'Cancelar').count()) === 0,
    '52j. com o 800 gravado, o rodapé diz "Fechar"',
  );
});

await bloco('52k descarte da vista (1180 x 820): "Faz curva" e, sem espera, "Voltar para a planta": sem "Ocorreu um erro interno" e sem erro de página', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Faz curva 52k');
  await registroA300(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  // Os dois cliques no mesmo `evaluate`, um el.click() logo após o outro: o "Voltar" cai antes de a tela se refazer
  // do "Faz curva" (o toque duplo de verdade, sem espera entre os dois).
  const achou = await pagina.evaluate(() => {
    const faz = [...document.querySelectorAll('section.painel-croqui button')].find(
      (b) => b.getAttribute('aria-label') === 'Faz curva no caminho Cima',
    );
    const voltar = [...document.querySelectorAll('section.vista-parede button')].find(
      (b) => b.textContent.trim() === 'Voltar para a planta',
    );
    if (!faz || !voltar) return [!!faz, !!voltar];
    faz.click();
    voltar.click();
    return [true, true];
  });
  confere(achou.every(Boolean), `52k. "Faz curva" e "Voltar para a planta" achados (${JSON.stringify(achou)})`);
  await pagina.waitForTimeout(1000);
  const texto = await pagina.evaluate(() => document.body.innerText);
  confere(!texto.includes('Ocorreu um erro interno'), '52k. sem "Ocorreu um erro interno"');
  confere(erros.length === 0, `52k. sem erro de página (${erros.length})`);
});

// ---- Bloco 52l (Q4g, item 1): o teclado não anda depois do primeiro dígito. O centro da tecla fica no conteúdo do
// miolo (sem a rolagem), para a comparação não depender de quanto o miolo rolou.
const centroNoMioloQ4g = (pagina, rotulo) =>
  pagina.evaluate((r) => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    const tecla = [...document.querySelectorAll('[role="group"][aria-label="Teclado da medida"] button')].find(
      (b) => b.textContent.trim() === r,
    );
    if (!miolo || !tecla) return null;
    tecla.scrollIntoView({ block: 'nearest' });
    const t = tecla.getBoundingClientRect();
    const m = miolo.getBoundingClientRect();
    return [t.left + t.width / 2 - m.left + miolo.scrollLeft, t.top + t.height / 2 - m.top + miolo.scrollTop];
  }, rotulo);
// Toca no ponto guardado (do conteúdo do miolo), convertido pela rolagem de agora.
const tocarNoMioloQ4g = async (pagina, [x, y]) => {
  const [vx, vy] = await pagina.evaluate(([px, py]) => {
    const miolo = document.querySelector('section.painel-croqui .painel-miolo');
    const m = miolo.getBoundingClientRect();
    return [m.left + px - miolo.scrollLeft, m.top + py - miolo.scrollTop];
  }, [x, y]);
  await pagina.mouse.click(vx, vy);
  await pausaQ4f(pagina, 200);
};
const teclaQ4g = (pagina, c) =>
  pagina.getByRole('group', { name: 'Teclado da medida' }).getByRole('button', { name: c, exact: true });
const mesmoLugarQ4g = (antes, depois) =>
  !!antes && !!depois && Math.abs(antes[0] - depois[0]) <= 1 && Math.abs(antes[1] - depois[1]) <= 1;

async function cenarioTecladoParadoQ4g(contexto, erros, largura, altura) {
  const rotulo = `52l ${largura}x${altura}`;
  // (a) "cima 500, direita 800, cima" e "baixo" ligado: a tecla "5" não sai do lugar quando o "7" é tocado.
  let pagina = await paginaNova(contexto, erros);
  await pagina.setViewportSize({ width: largura, height: altura });
  await pagina.waitForTimeout(400);
  await novoProjeto(pagina, `Faz curva ${rotulo} a`);
  await registroA300(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '500');
  await curvaPara52(pagina, 'Cima');
  await digitarNoTeclado(pagina, '800');
  await ladoNoPainel(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  await botaoDoTrechoQ4f(pagina, 'cima', 0).click();
  await pausaQ4f(pagina);
  confere(
    (await notasQ4f(pagina, 'cima')).includes('curva a 1600 mm do piso'),
    `${rotulo}. antes do dígito, a nota do trecho 0 está na tela (${JSON.stringify(await notasQ4f(pagina, 'cima'))})`,
  );
  const cinco = await centroNoMioloQ4g(pagina, '5');
  await teclaQ4g(pagina, '7').click();
  await pausaQ4f(pagina);
  const cincoDepois = await centroNoMioloQ4g(pagina, '5');
  confere(
    mesmoLugarQ4g(cinco, cincoDepois),
    `${rotulo}. a tecla "5" não mudou de lugar depois do "7" (${JSON.stringify(cinco)} -> ${JSON.stringify(cincoDepois)})`,
  );
  confere((await valorDoAtivo52(pagina)) === '7', `${rotulo}. o trecho mostra o 7 (${await valorDoAtivo52(pagina)})`);

  // (b) "cima 2000" com nota de "passa" (várias linhas): "1100" pelas teclas guardadas antes do primeiro dígito.
  pagina = await paginaNova(contexto, erros);
  await pagina.setViewportSize({ width: largura, height: altura });
  await pagina.waitForTimeout(400);
  await novoProjeto(pagina, `Faz curva ${rotulo} b`);
  await registroA300(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '2000');
  await curvaPara52(pagina, 'Cima');
  await digitarNoTeclado(pagina, '800');
  await ladoNoPainel(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  await botaoDoTrechoQ4f(pagina, 'cima', 0).click();
  await pausaQ4f(pagina);
  const alertas = await painelDaVista(pagina).locator('.caminho-do-lado[data-lado="cima"] p.nota-da-curva.alerta:not(.escondida)').allInnerTexts();
  confere(
    alertas.length === 1 && alertas[0].includes('A curva ficaria a 3100 mm do piso'),
    `${rotulo}. a nota de "passa" está na tela (${JSON.stringify(alertas)})`,
  );
  const teclas = {};
  for (const c of ['1', '0']) teclas[c] = await centroNoMioloQ4g(pagina, c);
  for (const c of ['1', '1', '0', '0']) await tocarNoMioloQ4g(pagina, teclas[c]);
  confere((await valorDoAtivo52(pagina)) === '1100', `${rotulo}. "1100" pelas teclas guardadas (${await valorDoAtivo52(pagina)})`);
}

await bloco('52l teclado parado (375 x 667 e 1180 x 820): a tecla "5" não sai do lugar com o primeiro dígito, e "1100" sai pelas teclas guardadas antes do primeiro dígito, com a nota de "passa" na tela', async (contexto, erros) => {
  for (const [largura, altura] of [
    [375, 667],
    [1180, 820],
  ]) {
    await cenarioTecladoParadoQ4g(contexto, erros, largura, altura);
  }
});

// ---- Bloco 52m (Q4g, item 5): a linha "Vira para:" do "Baixo" cabe no miolo. Sem rolar ela não caberia; a tela rola
// o miolo o mínimo, e a linha fica inteira dentro dele.
await bloco('52m escolha do Baixo (375 x 667): "Cima" com duas curvas e "Baixo" reto; "Faz curva" do Baixo abre "Vira para:" inteiro no miolo, sem rolar antes', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await pagina.setViewportSize({ width: 375, height: 667 });
  await pagina.waitForTimeout(400);
  await novoProjeto(pagina, 'Faz curva 52m');
  await registroA300(pagina);
  await abrirRegistro52(pagina);
  await cimaLiga52(pagina);
  await curvaPara52(pagina, 'Direita');
  await digitarNoTeclado(pagina, '500');
  await curvaPara52(pagina, 'Cima');
  await digitarNoTeclado(pagina, '800');
  await ladoNoPainel(pagina, 'Baixo').click();
  await pausaQ4f(pagina);
  const rolagemAntes = await painelDaVista(pagina)
    .locator('.painel-miolo')
    .evaluate((m) => {
      m.scrollTop = 0;
      return m.scrollTop;
    });
  confere(rolagemAntes === 0, `52m. o miolo está no topo antes de "Faz curva" (${rolagemAntes})`);
  // Pelo DOM: o `click` do Playwright rolaria o miolo sozinho até o botão.
  await faz(pagina, 'Baixo').evaluate((el) => el.click());
  await pausaQ4f(pagina);
  const linha = await painelDaVista(pagina)
    .locator('.caminho-do-lado[data-lado="baixo"] .vira-para')
    .evaluate((el) => {
      const miolo = el.closest('.painel-miolo');
      const m = miolo.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      // A posição da linha no conteúdo do miolo (sem a rolagem de agora): se passa da altura visível, sem rolar não cabia.
      const fundoNoConteudo = r.bottom - m.top + miolo.scrollTop;
      return {
        dentro: r.top >= m.top - 1 && r.bottom <= m.bottom + 1 && r.left >= m.left - 1 && r.right <= m.right + 1,
        fundoNoConteudo,
        alturaVisivel: miolo.clientHeight,
        rolou: miolo.scrollTop,
        texto: el.innerText,
      };
    });
  confere(
    linha.fundoNoConteudo > linha.alturaVisivel,
    `52m. sem rolar, a linha "Vira para:" não caberia (fundo ${linha.fundoNoConteudo.toFixed(0)} px, miolo ${linha.alturaVisivel} px)`,
  );
  confere(linha.dentro, `52m. a linha "Vira para:" fica inteira dentro do miolo (rolou ${linha.rolou} px)`);
  confere(
    linha.texto.includes('Vira para:') && linha.texto.includes('Esquerda') && linha.texto.includes('Direita'),
    `52m. a linha traz "Vira para:", Esquerda e Direita (${JSON.stringify(linha.texto)})`,
  );
});

// Parte 2 do contrato 3b (blocos 60 a 69): o celular na parede de frente. Cada bloco monta a própria parede com janela.
const CELULAR_402 = { largura: 402, altura: 874 };
const CELULAR_874 = { largura: 874, altura: 402 };

// `true` se o centro do elemento está na janela e é ele (ou um filho) o que recebe o toque.
async function alcancavel(loc) {
  return loc
    .evaluate((el) => {
      const r = el.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) return false;
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      if (cx < 0 || cy < 0 || cx > innerWidth || cy > innerHeight) return false;
      const no = document.elementFromPoint(cx, cy);
      return !!no && (no === el || el.contains(no));
    })
    .catch(() => false);
}

// Um projeto com uma janela na parede de baixo, com a vista aberta, no tamanho do celular.
async function celularNaParede(contexto, erros, nome, tamanho) {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, nome);
  await salaComAbertura(pagina, 'Janela', 0);
  await pagina.setViewportSize({ width: tamanho.largura, height: tamanho.altura });
  await pagina.waitForTimeout(400);
  return pagina;
}

// Com a parede aberta por trás (Planta ou 3D): a seta se chama "Projetos", e Salvar fica, sem Desfazer nem Refazer.
async function cabecalhoComParedeAtras(pagina, rotulo) {
  const cab = pagina.locator('header.barra-celular');
  confere((await cab.getByRole('button', { name: 'Projetos', exact: true }).count()) === 1, `61. ${rotulo}: a seta tem o nome "Projetos"`);
  confere((await cab.getByRole('button', { name: /^Salvar( alterações)?$/ }).count()) === 1, `61. ${rotulo}: "Salvar" presente`);
  confere((await cab.getByRole('button', { name: /^Desfazer/ }).count()) === 0, `61. ${rotulo}: sem "Desfazer"`);
  confere((await cab.getByRole('button', { name: /^Refazer/ }).count()) === 0, `61. ${rotulo}: sem "Refazer"`);
}

// O teclado da medida e os dois botões do rodapé, dentro da janela e sem rolar, no painel aberto.
async function conferirTeclado(pagina, rotulo) {
  const medidas = await painelDaVista(pagina).evaluate((painel) => {
    const teclado = painel.querySelector('[role="group"][aria-label="Teclado da medida"]');
    const teclas = teclado ? [...teclado.querySelectorAll('button')] : [];
    const dentro = (r) => r.left >= -1 && r.top >= -1 && r.right <= innerWidth + 1 && r.bottom <= innerHeight + 1;
    const miolo = painel.querySelector('.painel-miolo');
    return {
      teclas: teclas.length,
      teclasDentro: teclas.every((b) => dentro(b.getBoundingClientRect())),
      textoCabe: teclas.every((b) => b.scrollWidth <= b.clientWidth),
      mioloSemRolar: miolo ? miolo.scrollHeight <= miolo.clientHeight + 1 : false,
    };
  });
  confere(medidas.teclas > 0 && medidas.teclasDentro, `${rotulo}: as teclas inteiras na janela (${medidas.teclas} teclas)`);
  confere(medidas.textoCabe, `${rotulo}: nenhum texto de tecla cortado`);
  confere(medidas.mioloSemRolar, `${rotulo}: o miolo do painel não rola`);
  const { width, height } = pagina.viewportSize();
  for (const nome of ['Cancelar', 'Confirmar']) {
    const caixa = await botaoDoPainel(pagina, nome).boundingBox();
    confere(
      !!caixa && caixa.x >= -1 && caixa.y >= -1 && caixa.x + caixa.width <= width + 1 && caixa.y + caixa.height <= height + 1,
      `${rotulo}: "${nome}" inteiro na janela (${JSON.stringify(caixa)})`,
    );
  }
}

await bloco('60 celular: comandos alcançáveis na parede de frente (402 x 874 e 874 x 402)', async (contexto, erros) => {
  for (const tamanho of [CELULAR_402, CELULAR_874]) {
    const rotulo = `60 ${tamanho.largura} x ${tamanho.altura}`;
    const pagina = await celularNaParede(contexto, erros, 'Celular comandos', tamanho);
    const cab = pagina.locator('header.barra-celular');
    const comandos = {
      'Voltar para a planta': cab.getByRole('button', { name: 'Voltar para a planta', exact: true }),
      Desfazer: cab.getByRole('button', { name: /^Desfazer/ }),
      Refazer: cab.getByRole('button', { name: /^Refazer/ }),
      Salvar: cab.getByRole('button', { name: /^Salvar( alterações)?$/ }),
      'nome do projeto': cab.locator('.nome-do-projeto'),
      Croqui: pagina.getByRole('tab', { name: 'Croqui', exact: true }),
      Planta: pagina.getByRole('tab', { name: 'Planta', exact: true }),
      '3D': pagina.getByRole('tab', { name: '3D', exact: true }),
      'Marcar ponto': botaoDaVista(pagina, 'Marcar ponto'),
      'Desenhar móvel': botaoDaVista(pagina, 'Desenhar móvel'),
      Mais: pagina.getByRole('button', { name: 'Mais', exact: true }),
    };
    for (const [nome, loc] of Object.entries(comandos)) {
      confere(await alcancavel(loc), `${rotulo}: "${nome}" alcançável`);
    }
    confere(
      await pagina.evaluate(() => document.documentElement.scrollHeight <= innerHeight + 1),
      `${rotulo}: sem rolagem vertical da página`,
    );
    await pagina.getByRole('button', { name: 'Mais', exact: true }).click();
    await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
    const mais = pagina.locator('section[aria-label="Mais"]');
    for (const nome of ['Ajustar', 'Desenhar com o dedo', 'Exportar', 'Renomear']) {
      // Deitado, o "Mais" rola por dentro.
      await mais.getByRole('button', { name: nome, exact: true }).scrollIntoViewIfNeeded();
      confere(await alcancavel(mais.getByRole('button', { name: nome, exact: true })), `${rotulo}: no "Mais", "${nome}" alcançável`);
    }
    confere((await pagina.getByRole('button', { name: 'Como desenhar', exact: true }).count()) === 0, `${rotulo}: sem "Como desenhar"`);
    await pagina.close();
  }
});

await bloco('60b celular: numa parede com outro lado, as quatro colunas da barra ficam ao alcance (402 x 874 e 874 x 402)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Celular-outro-lado');
  await salaComDivisoria(pagina, { divisoria: true });
  await abrirVistaEm(pagina, -40, -900);
  for (const tamanho of [CELULAR_402, CELULAR_874]) {
    await pagina.setViewportSize({ width: tamanho.largura, height: tamanho.altura });
    await pagina.waitForTimeout(400);
    for (const nome of ['Marcar ponto', 'Desenhar móvel', 'Ver do outro lado', 'Mais']) {
      const botao = pagina.locator('section.vista-parede').getByRole('button', { name: nome, exact: true });
      confere((await botao.count()) === 1 && (await alcancavel(botao)), `60b ${tamanho.largura} x ${tamanho.altura}: "${nome}" alcançável`);
    }
  }
  const titulo = () => pagina.locator('.titulo-da-vista').getAttribute('title');
  const antes = await titulo();
  await pagina.getByRole('button', { name: 'Ver do outro lado', exact: true }).click();
  await pagina.waitForTimeout(400);
  confere((await titulo()) !== antes, `60b. "Ver do outro lado" troca o lado (${antes} -> ${await titulo()})`);
});

await bloco('61 celular: a seta volta à planta do croqui, de novo à lista; em Planta e 3D a parede fica aberta por trás', async (contexto, erros) => {
  const pagina = await celularNaParede(contexto, erros, 'Celular voltar', CELULAR_402);
  const seta = pagina.locator('header.barra-celular').getByRole('button', { name: 'Voltar para a planta', exact: true });
  await seta.click();
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 }).catch(() => {});
  confere((await abaEscolhida(pagina)).includes('Croqui'), `61. a seta leva à planta do croqui (aba: ${await abaEscolhida(pagina)})`);
  confere((await pagina.locator('svg.folha').count()) === 1, '61. a folha do croqui está na tela');
  confere(
    (await pagina.locator('header.barra-celular').getByRole('button', { name: 'Projetos', exact: true }).count()) === 1,
    '61. no croqui sem parede, a seta tem o nome "Projetos"',
  );
  await abrirVistaEm(pagina, -900, -1470);
  await clicarAba(pagina, 'Planta');
  await pagina.waitForTimeout(400);
  await cabecalhoComParedeAtras(pagina, 'Planta');
  await clicarAba(pagina, '3D');
  await pagina.waitForTimeout(400);
  await cabecalhoComParedeAtras(pagina, '3D');
  await clicarAba(pagina, 'Croqui');
  await esperarFolhaParada(pagina);
  confere((await pagina.locator('section.vista-parede').count()) === 1, '61. de volta ao Croqui, a parede continua aberta');
  // Toque duplo na seta: o segundo toque, já em "Projetos", não tira a pessoa do projeto.
  const caixa = await seta.boundingBox();
  await pagina.mouse.dblclick(caixa.x + caixa.width / 2, caixa.y + caixa.height / 2);
  await pagina.waitForSelector('section.vista-parede', { state: 'detached', timeout: 5_000 }).catch(() => {});
  await pagina.waitForTimeout(700);
  confere((await pagina.locator('svg.folha').count()) === 1, '61. o toque duplo na seta para na planta');
  await pagina.locator('header.barra-celular').getByRole('button', { name: 'Projetos', exact: true }).click();
  const naLista = await esperarLista(pagina).then(() => true, () => false);
  confere(naLista, '61. a segunda toque da seta leva à lista dos projetos');
});

await bloco('62 celular: "Salvar" com a medida digitada recusa dentro do painel; confirmada e salva, a largura fica depois de recarregar', async (contexto, erros) => {
  const pagina = await celularNaParede(contexto, erros, 'Celular-salvar', CELULAR_402);
  const salvar = pagina.locator('header.barra-celular').getByRole('button', { name: /^Salvar( alterações)?$/ });
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  await salvar.click();
  await pagina.waitForTimeout(300);
  confere((await textoDoPainel(pagina)).includes(MSG_SALVAR_ANTES), '62. "Salvar" com 850 digitado põe a frase dentro do painel');
  confere((await numeroDoCampo(pagina, 'Largura')) === 850, '62. o 850 continua no campo');
  // Com as outras medidas tocadas, "Confirmar" fecha (sem isso ele grava e continua pedindo as que faltam).
  await conferirCampos(pagina, ['Do canto esquerdo', 'Altura', 'Peitoril']);
  await botaoDoPainel(pagina, 'Confirmar').click();
  confere(await painelSumiu(pagina), '62. "Confirmar" fecha o painel');
  await salvar.click();
  await pagina.waitForTimeout(500);
  await pagina.reload();
  await esperarLista(pagina);
  await pagina
    .locator('article.projeto', { has: pagina.locator('h3:text-is("Celular-salvar")') })
    .getByRole('button', { name: /^Abrir$/ })
    .click();
  // Um projeto que já existe abre na Planta.
  await clicarAba(pagina, 'Croqui');
  await esperarFolhaParada(pagina);
  await abrirVistaEm(pagina, -900, -1470);
  const largura = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  confere(Math.abs(largura - 850) <= 1, `62. depois de recarregar, a janela tem 850 (${largura})`);
});

await bloco('63 celular: "Desfazer móvel novo" com a prévia aberta só tira a prévia, e o desenho segue ligado', async (contexto, erros) => {
  const pagina = await celularNaParede(contexto, erros, 'Celular previa', CELULAR_402);
  const janela = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO);
  await esperarPainel(pagina);
  const desfazer = pagina.locator('header.barra-celular').getByRole('button', { name: 'Desfazer móvel novo', exact: true });
  confere((await desfazer.count()) === 1, '63. o botão do cabeçalho diz "Desfazer móvel novo"');
  await desfazer.click();
  confere(await painelSumiu(pagina), '63. "Desfazer móvel novo" tira a prévia e o painel');
  await pagina.waitForTimeout(300);
  const depois = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  confere(depois === janela, `63. a janela, que era o último passo, continua (${depois}, era ${janela})`);
  confere(!(await textoDaFaixa(pagina)).includes(MSG_LIMITE), '63. e não tenta desfazer outro passo (sem a frase do limite)');
  confere(
    (await pagina.locator('section.vista-parede button[aria-label="Parar de desenhar móvel"]').count()) === 1,
    '63. o desenho segue ligado',
  );
});

await bloco('64 celular: "Desfazer" e "Refazer" de uma largura de janela confirmada na vista', async (contexto, erros) => {
  const pagina = await celularNaParede(contexto, erros, 'Celular desfazer janela', CELULAR_402);
  const antes = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await botaoDoPainel(pagina, 'Confirmar').click();
  await painelSumiu(pagina);
  const depois = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  confere(Math.abs(depois - 900) <= 1, `64. a janela vira 900 (${depois})`);
  await pagina.locator('section.vista-parede, header.barra-celular').getByRole('button', { name: /^Desfazer/ }).click();
  await pagina.waitForTimeout(400);
  const volta = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  confere(Math.abs(volta - antes) <= 1, `64. "Desfazer" devolve a largura de antes (${volta}, era ${antes})`);
  await pagina.locator('section.vista-parede, header.barra-celular').getByRole('button', { name: /^Refazer/ }).click();
  await pagina.waitForTimeout(400);
  const refeito = (await cotasDe(pagina, 'abertura-largura'))[0]?.valor ?? NaN;
  confere(Math.abs(refeito - 900) <= 1, `64. "Refazer" põe 900 de volta (${refeito})`);
});

await bloco('65 celular: "Mais" com painel, prévia e janela; Esc e "Ajustar" fecham; "Renomear" mantém a parede', async (contexto, erros) => {
  const mais = (pagina) => pagina.getByRole('button', { name: 'Mais', exact: true });
  const painelMais = (pagina) => pagina.locator('section[aria-label="Mais"]');
  // De a até c, deitado: em pé o painel cobre a barra de baixo, como no croqui.
  let pagina = await celularNaParede(contexto, erros, 'Celular mais a', CELULAR_874);
  try {
    await tocarCorpoDaAbertura(pagina);
    await esperarPainel(pagina);
    await mais(pagina).click({ timeout: 8_000 });
    await painelMais(pagina).waitFor({ timeout: 5_000 });
    confere((await painelMais(pagina).count()) === 1, '65a. com o painel aberto e nada digitado, "Mais" abre');
    confere(
      (await pagina.locator('section.painel-croqui:not([aria-label="Mais"])').count()) === 0,
      '65a. e o painel da janela fecha',
    );
  } catch (erro) {
    confere(false, `65a. "Mais" com o painel aberto e nada digitado: ${erro.message.split('\n')[0]}`);
  }
  await pagina.close();

  pagina = await celularNaParede(contexto, erros, 'Celular mais b', CELULAR_874);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '900');
  await mais(pagina).click();
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0 && (await painelDaVista(pagina).count()) === 1, '65b. com medida digitada, "Mais" recusa e o painel fica');
  confere((await numeroDoCampo(pagina, 'Largura')) === 900, '65b. o 900 continua no campo');
  await pagina.close();

  pagina = await celularNaParede(contexto, erros, 'Celular mais c', CELULAR_874);
  await ligarDesenho(pagina);
  await riscarNaVista(pagina, CONTORNO_BALCAO_EXATO);
  await esperarPainel(pagina);
  await mais(pagina).click();
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0 && (await painelDaVista(pagina).count()) === 1, '65c. com "Móvel novo" aberto, "Mais" recusa e a prévia fica');
  await pagina.close();

  pagina = await celularNaParede(contexto, erros, 'Celular mais d', CELULAR_402);
  await mais(pagina).click();
  await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
  await tocarCorpoDaAbertura(pagina);
  await pagina.waitForTimeout(400);
  confere((await painelMais(pagina).count()) === 0 && (await tituloDoPainel(pagina)) === 'Janela', '65d. tocar na janela com "Mais" aberto fecha o "Mais" e abre a janela');
  await pagina.close();

  pagina = await celularNaParede(contexto, erros, 'Celular mais e', CELULAR_402);
  await mais(pagina).click();
  await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
  await pagina.keyboard.press('Escape');
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0, '65e. Esc fecha o "Mais"');
  await pagina.close();

  pagina = await celularNaParede(contexto, erros, 'Celular mais f', CELULAR_402);
  await mais(pagina).click();
  await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
  await painelMais(pagina).getByRole('button', { name: 'Ajustar', exact: true }).click();
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0, '65f. "Ajustar" fecha o "Mais"');
  await pagina.close();

  pagina = await celularNaParede(contexto, erros, 'Celular mais g', CELULAR_402);
  await mais(pagina).click();
  await pagina.waitForSelector('section[aria-label="Mais"]', { timeout: 5_000 });
  await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
  await pagina.waitForTimeout(300);
  confere((await pagina.locator('section.vista-parede').count()) === 1, '65g. "Renomear" mantém a parede de frente aberta');
  await pagina.close();

  // Nome vazio: a frase sai dentro do "Mais", e o aviso da largura estimada não cobre os botões dele.
  for (const tamanho of [CELULAR_402, { largura: 375, altura: 667 }, CELULAR_874, { largura: 667, altura: 375 }]) {
    const rotulo = `65h ${tamanho.largura} x ${tamanho.altura}`;
    pagina = await celularNaParede(contexto, erros, 'Celular mais h', tamanho);
    await mais(pagina).click();
    await painelMais(pagina).waitFor({ timeout: 5_000 });
    await painelMais(pagina).locator('input').fill('');
    await painelMais(pagina).getByRole('button', { name: 'Renomear', exact: true }).click();
    const frase = painelMais(pagina).getByText('Dê um nome ao projeto.');
    await frase.waitFor({ timeout: 5_000 }).catch(() => {});
    confere(await alcancavel(frase), `${rotulo}: "Dê um nome ao projeto." aparece no "Mais"`);
    const ajustarDoMais = painelMais(pagina).getByRole('button', { name: 'Ajustar', exact: true });
    await ajustarDoMais.scrollIntoViewIfNeeded();
    // A faixa não recebe toque (`pointer-events: none`): para medir quem está por cima, ela passa a receber.
    await pagina.addStyleTag({ content: '.faixas-folha, .faixas-folha * { pointer-events: auto !important; }' });
    confere((await textoDaFaixa(pagina)).includes(AVISO_ESTIMADA), `${rotulo}: o aviso da largura estimada ainda está na faixa`);
    confere(await alcancavel(ajustarDoMais), `${rotulo}: nada cobre o "Ajustar"`);
    await capturar(pagina, `parede-65h-${tamanho.largura}.png`);
    await pagina.close();
  }

  // Deitado, a barra fica livre com o "Mais" aberto: "Móvel" e o tipo armado o fecham.
  pagina = await celularNaParede(contexto, erros, 'Celular mais i', CELULAR_874);
  await mais(pagina).click();
  await painelMais(pagina).waitFor({ timeout: 5_000 });
  await botaoDaVista(pagina, 'Desenhar móvel').click();
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0, '65i. "Móvel" com o "Mais" aberto o fecha');
  confere((await botaoDaVista(pagina, 'Parar de desenhar móvel').count()) === 1, '65i. e o desenho liga');
  await armarTipo(pagina, 'Registro de água');
  await mais(pagina).click();
  await painelMais(pagina).waitFor({ timeout: 5_000 });
  await botaoDaVista(pagina, /^Parar de marcar/).click();
  await pagina.waitForTimeout(300);
  confere((await painelMais(pagina).count()) === 0, '65i. desarmar o ponto com o "Mais" aberto o fecha');
  await pagina.close();
});

await bloco('66 celular: teclado inteiro nos painéis do ponto, da janela e do móvel (667 x 375, 874 x 402, 402 x 874; ponto e janela também em 375 x 667)', async (contexto, erros) => {
  const tamanhos = [
    { largura: 667, altura: 375 },
    { largura: 874, altura: 402 },
    { largura: 402, altura: 874 },
    { largura: 375, altura: 667 },
  ];
  for (const tamanho of tamanhos) {
    const rotulo = `66 ${tamanho.largura} x ${tamanho.altura}`;
    let pagina = await celularNaParede(contexto, erros, 'Celular teclado janela', tamanho);
    await tocarCorpoDaAbertura(pagina);
    await esperarPainel(pagina);
    await campoDoPainel(pagina, 'Largura').click();
    await conferirTeclado(pagina, `${rotulo} janela`);
    await pagina.close();

    pagina = await paginaNova(contexto, erros);
    await novoProjeto(pagina, 'Celular teclado ponto');
    await abrirSalaDeBaixo(pagina, { travada: true });
    await pagina.setViewportSize({ width: tamanho.largura, height: tamanho.altura });
    await pagina.waitForTimeout(400);
    await armarTipo(pagina, 'Registro de água');
    await tocarNaVista(pagina, 1234, 500);
    await esperarPainel(pagina);
    await campoDoPainel(pagina, 'Do canto esquerdo').click();
    await conferirTeclado(pagina, `${rotulo} ponto`);
    await pagina.close();

    if (tamanho.largura !== 375) {
      pagina = await paginaNova(contexto, erros);
      await novoProjeto(pagina, 'Celular teclado movel');
      await balcaoNaSala(pagina);
      await pagina.setViewportSize({ width: tamanho.largura, height: tamanho.altura });
      await pagina.waitForTimeout(400);
      await tocarNoBalcao(pagina);
      await esperarPainel(pagina);
      await campoDoPainel(pagina, 'Largura').click();
      await conferirTeclado(pagina, `${rotulo} móvel`);
      await pagina.close();
    }
  }
});

await bloco('67 celular: móvel ligado com o dedo desligado mostra "Dedo desligado. Ligar"; tocar liga e o botão some', async (contexto, erros) => {
  const pagina = await celularNaParede(contexto, erros, 'Celular dedo', CELULAR_402);
  await ligarDesenho(pagina);
  const ligar = pagina.locator('button', { hasText: 'Dedo desligado. Ligar' });
  confere((await ligar.count()) === 1, '67. aparece "Dedo desligado. Ligar"');
  await ligar.click();
  await pagina.waitForTimeout(400);
  confere((await ligar.count()) === 0, '67. tocar liga o dedo e o botão some');
});

await bloco('68 celular: girar 402 x 874 → 874 x 402 → 402 x 874 com 850 digitado na janela: painel, número e parede continuam', async (contexto, erros) => {
  const pagina = await celularNaParede(contexto, erros, 'Celular girar', CELULAR_402);
  await tocarCorpoDaAbertura(pagina);
  await esperarPainel(pagina);
  await campoDoPainel(pagina, 'Largura').click();
  await digitarNoTeclado(pagina, '850');
  for (const tamanho of [CELULAR_874, CELULAR_402]) {
    await pagina.setViewportSize({ width: tamanho.largura, height: tamanho.altura });
    await pagina.waitForTimeout(500);
    const rotulo = `68 ${tamanho.largura} x ${tamanho.altura}`;
    confere((await painelDaVista(pagina).count()) === 1, `${rotulo}: o painel continua`);
    confere((await numeroDoCampo(pagina, 'Largura')) === 850, `${rotulo}: o 850 continua`);
    confere((await pagina.locator('section.vista-parede').count()) === 1, `${rotulo}: a parede continua aberta`);
  }
});

await bloco('69 celular: numa aba só leitura, o cabeçalho não tem "Salvar", na Planta nem no Croqui (a parede de frente não abre: bloco 25)', async (contexto, erros) => {
  const pagina = await paginaNova(contexto, erros);
  await novoProjeto(pagina, 'Celular-so-leitura');
  await salaComAbertura(pagina, 'Janela', 0);
  await pagina.getByRole('button', { name: 'Salvar', exact: false }).first().click().catch(() => {});
  await pagina.waitForTimeout(500);
  const outra = await contexto.newPage();
  ligarErros(outra, erros);
  await outra.goto(base, { waitUntil: 'load' });
  await esperarLista(outra);
  await outra.setViewportSize({ width: CELULAR_402.largura, height: CELULAR_402.altura });
  await outra
    .locator('article.projeto', { has: outra.locator('h3:text-is("Celular-so-leitura")') })
    .getByRole('button', { name: /^Abrir$/ })
    .click();
  await outra.waitForSelector('p.aviso:has-text("só leitura")', { timeout: 30_000 });
  for (const aba of ['Planta', 'Croqui']) {
    await clicarAba(outra, aba);
    await outra.waitForTimeout(300);
    const cab = outra.locator('header.barra-celular');
    confere((await cab.locator('.nome-do-projeto').count()) === 1, `69. ${aba}: o cabeçalho do celular está na tela`);
    confere((await cab.getByRole('button', { name: /^Salvar/ }).count()) === 0, `69. ${aba}: sem "Salvar" no cabeçalho`);
  }
});

// 70 (contrato 4c): 850 digitado na largura da janela na parede de frente. Planta e 3D (e Projetos, no tablet)
// recusam com a frase dentro do painel, e o 850 fica; "Cancelar" libera a saída.
const FRASE_70 = 'Confirme ou cancele a medida primeiro.';
const abaAtiva70 = (pagina) => pagina.locator('nav.abas [role=tab][aria-selected=true]').innerText().catch(() => '');
async function saida70(pagina, rotulo) {
  await pagina.waitForTimeout(400);
  const croqui = (await abaAtiva70(pagina)) === 'Croqui';
  const painel = await textoDoPainel(pagina);
  confere(croqui && painel.includes('850') && painel.includes(FRASE_70), `70 ${rotulo}: fica na Croqui, o 850 fica e a frase aparece dentro do painel (Croqui: ${croqui}, painel: ${JSON.stringify(painel.slice(0, 160))})`);
}
for (const tamanho of [CELULAR_402, { largura: 1180, altura: 820 }]) {
  await bloco(`70 medida digitada na parede de frente segura a saída (${tamanho.largura} x ${tamanho.altura})`, async (contexto, erros) => {
    const pagina = await celularNaParede(contexto, erros, 'Parede-70', tamanho);
    await tocarCorpoDaAbertura(pagina);
    await esperarPainel(pagina);
    await campoDoPainel(pagina, 'Largura').click();
    await digitarNoTeclado(pagina, '850');
    for (const aba of ['Planta', '3D']) {
      await pagina.locator('nav.abas').getByRole('tab', { name: aba, exact: true }).click();
      await saida70(pagina, aba);
    }
    if (tamanho.largura > 600) {
      await pagina.locator('header.barra-celular').getByRole('button', { name: 'Projetos', exact: true }).click();
      await saida70(pagina, 'Projetos');
    }
    await painelDaVista(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
    await pagina.locator('nav.abas').getByRole('tab', { name: 'Planta', exact: true }).click();
    const depois = await abaAtiva70(pagina);
    confere(depois === 'Planta', `70 ${tamanho.largura} x ${tamanho.altura}: depois de Cancelar, a Planta abre (aba: ${depois})`);
  }, { escala: 1 });
}

// 70a: a parede de frente do tablet usa a tela nova, como a Planta: as mesmas classes e um cabeçalho só, sem a barra antiga.
for (const tamanho of [{ largura: 1180, altura: 820 }, { largura: 820, altura: 1180 }]) {
  const rotulo = `${tamanho.largura} x ${tamanho.altura}`;
  await bloco(`70a classes da tela na parede de frente (${rotulo})`, async (contexto, erros) => {
    const pagina = await celularNaParede(contexto, erros, 'Parede-70a', tamanho);
    const conferirTela = async (onde, comParede) => {
      const tela = await pagina.evaluate(() => ({
        classes: ['nova', 'tablet'].filter((c) => document.body.classList.contains(c)).join(' '),
        cabecalhos: document.querySelectorAll('header.barra-celular').length,
        antiga: document.querySelectorAll('nav.projetos-abertos').length,
        paredes: document.querySelectorAll('section.vista-parede').length,
      }));
      confere(
        tela.classes === 'nova tablet' && tela.cabecalhos === 1 && tela.antiga === 0 && (!comParede || tela.paredes === 1),
        `70a ${rotulo}: ${onde}: "nova" e "tablet", um cabeçalho novo e sem a barra antiga (${JSON.stringify(tela)})`,
      );
    };
    const irPara = async (nome) => {
      await pagina.locator('nav.abas').getByRole('tab', { name: nome, exact: true }).click();
      await pagina.waitForTimeout(400);
    };
    await conferirTela('na parede de frente', true);
    await irPara('Planta');
    await conferirTela('na Planta', false);
    await irPara('Croqui');
    await conferirTela('de volta à parede de frente', true);
  }, { escala: 1 });
}

// 70b (contrato 4c, correção 1): com 850 digitado na parede de frente, "Voltar para a planta" (a seta no celular, o botão
// no tablet) recusa e a vista continua. No tablet, na lista que o nome do projeto abre, o "×" do projeto da frente e o "Abrir…" recusam (o clique do "Abrir…"
// não abre o seletor de arquivo). Com o painel aberto SEM número digitado, "Voltar para a planta" volta direto.
for (const tamanho of [CELULAR_402, { largura: 1180, altura: 820 }]) {
  const rotulo = `${tamanho.largura} x ${tamanho.altura}`;
  await bloco(`70b voltar para a planta com medida digitada na parede de frente recusa (${rotulo})`, async (contexto, erros) => {
    const pagina = await celularNaParede(contexto, erros, 'Parede-70b', tamanho);
    await tocarCorpoDaAbertura(pagina);
    await esperarPainel(pagina);
    await campoDoPainel(pagina, 'Largura').click();
    await digitarNoTeclado(pagina, '850');
    const frasePor70b = async (quando) => {
      const painel = await textoDoPainel(pagina);
      confere(
        (await painelDaVista(pagina).count()) === 1 && painel.includes(FRASE_70) && painel.includes('850'),
        `70b ${rotulo}: ${quando}: a vista continua, o 850 fica e a frase aparece no painel (${JSON.stringify(painel.slice(0, 160))})`,
      );
    };

    await botaoDaVista(pagina, 'Voltar para a planta').click();
    await pagina.waitForTimeout(400);
    await frasePor70b('"Voltar para a planta" com medida digitada');

    if (tamanho.largura > 600) {
      const abrirALista = async () => {
        if ((await pagina.locator('section.lista-de-abertos').count()) === 0) await pagina.locator('button.nome-do-projeto').click();
        await pagina.waitForSelector('section.lista-de-abertos', { timeout: 5_000 });
      };
      await abrirALista();
      await pagina.getByRole('button', { name: 'Fechar Parede-70b', exact: true }).click();
      await pagina.waitForTimeout(400);
      confere(
        (await pagina.locator('.confirmar-fechar').count()) === 0,
        `70b ${rotulo}: o "×" do projeto da frente não abre a pergunta de fechar`,
      );
      await frasePor70b('o "×" do projeto da frente recusado');

      await abrirALista();
      const escolheu = pagina.waitForEvent('filechooser', { timeout: 1500 }).then(() => true, () => false);
      await pagina.locator('label.botao', { hasText: 'Abrir…' }).click();
      confere(!(await escolheu), `70b ${rotulo}: "Abrir…" recusado (o seletor de arquivo não abre)`);
      await pagina.waitForTimeout(400);
      await frasePor70b('o "Abrir…" recusado');
    }

    // Sem número digitado: "Cancelar" do painel, o balcão de novo, e "Voltar para a planta" volta direto.
    await painelDaVista(pagina).getByRole('button', { name: 'Cancelar', exact: true }).click();
    await pagina.waitForTimeout(400);
    await tocarCorpoDaAbertura(pagina);
    await esperarPainel(pagina);
    await botaoDaVista(pagina, 'Voltar para a planta').click();
    await pagina.waitForTimeout(600);
    confere((await painelDaVista(pagina).count()) === 0, `70b ${rotulo}: sem medida digitada, "Voltar para a planta" tira o painel`);
    // A planta é a aba "Croqui" (a Planta é a outra aba): o que sai é a vista da parede.
    const aba = await abaAtiva70(pagina);
    const vistaSaiu = (await pagina.locator('section.vista-parede').count()) === 0;
    confere(
      aba === 'Croqui' && vistaSaiu,
      `70b ${rotulo}: sem medida digitada, "Voltar para a planta" tira a parede e fica na planta (aba: ${aba}, vista da parede saiu: ${vistaSaiu})`,
    );
  }, { escala: 1 });
}

await navegador.close();
servidor.close();

if (SO && blocosRodados === 0) falhas.push(`AXIORDOS_SO=${SO}: nenhum bloco rodou`);
confere(errosGerais.length === 0, `sem erro no console (${errosGerais.length})`);
for (const e of errosGerais) console.log(`  ${e}`);

if (falhas.length > 0) {
  console.log(`\n${falhas.length} falha(s)`);
  for (const f of falhas) console.log(`  - ${f}`);
  process.exit(1);
}
console.log('\nteste da parede vista de frente no iPad: tudo certo');
