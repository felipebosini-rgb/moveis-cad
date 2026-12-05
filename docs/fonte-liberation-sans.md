# Fonte embutida: Liberation Sans

O pacote `cad2d` leva dentro do programa a fonte **Liberation Sans Regular** (versão 2.1.5), o
arquivo `crates/cad2d/assets/LiberationSans-Regular.ttf`. Ela é a fonte padrão do texto do desenho
2D (no lugar da Arial do AutoCAD) e dela saem o avanço, a caixa e o contorno das letras
(`cad2d::fonte`, lida com o `ttf-parser`).

## Licença

- A Liberation Sans é distribuída sob a **SIL Open Font License 1.1** (OFL). O texto completo e os
  avisos de direito autoral estão em `crates/cad2d/assets/LiberationSans-OFL.txt`, ao lado do
  arquivo da fonte.
- Direitos: *Digitized data copyright (c) 2010 Google Corporation with Reserved Font Arimo, Tinos and
  Cousine. Copyright (c) 2012 Red Hat, Inc. with Reserved Font Name Liberation.*
- A OFL permite embutir a fonte em um programa e vendê-lo, desde que cada cópia da fonte leve o
  aviso de direito autoral e o texto da licença (o que o arquivo `LiberationSans-OFL.txt` faz), que a
  fonte não seja vendida sozinha e que a fonte, modificada ou não, continue sob a OFL. O arquivo da
  fonte **não foi modificado**.
- O programa que usa a fonte não precisa ser licenciado pela OFL. O aviso deve também aparecer nas
  informações de licenças de terceiros do instalador do Axiordos Arq.
- O `ttf-parser` (leitor de fontes) é MIT ou Apache-2.0, à escolha.

## Por que não a Arial

A Arial é fonte comercial da Monotype/Microsoft e não pode ser embutida. A Liberation Sans foi
desenhada para ter os mesmos avanços da Arial: o texto ocupa o mesmo espaço. O desenho das letras
(a "tinta") é outro; a diferença e o que ela muda nas cotas estão em `docs/cad2d-rastreio.md`,
seção "Etapa 2A".

## Origem da tabela de calibração

A tabela `CALIBRACAO_AUTOCAD` (`crates/cad2d/src/fonte.rs`) guarda **medidas**: para 26 caracteres,
o avanço e a caixa da tinta (x mínimo e máximo, y mínimo e máximo, em unidades da fonte) que o
AutoCAD 2020 devolveu ao medir texto em Arial nos arquivos de referência `cad7` e `cad18` e nas
larguras da etapa 4 do projeto original em Pascal (tabela `Glifos`, `cad.cotas.pas`). São números
(fatos de medida) lidos de um programa em uso: não há código nem arquivo de fonte da Arial copiado,
e o desenho das letras vem sempre da Liberation Sans.
