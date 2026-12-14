# Marca do Axiordos Arq (ícone provisório)

- `axiordos-arq.svg`: o desenho (monograma A em petróleo #15434d e creme #f7f2e9, filete dourado).
- `axiordos-arq.ico`: ícone do Windows (16, 24, 32, 48, 64, 128 e 256 px), embutido no
  `axiordos-arq.exe` e no instalador pelo `build.rs` de cada pacote; atalhos, associação do
  `.axarq` e "Programas e Recursos" apontam para o ícone 0 do `.exe`.
- `axiordos-arq-64.png` e `axiordos-arq-256.png`: ícone das janelas (propriedade `icon` do Slint).

Para trocar o logo: substitua os quatro arquivos mantendo os nomes (os PNG gerados a partir do
SVG, e o `.ico` com as sete medidas, por exemplo `convert l16.png l24.png ... l256.png axiordos-arq.ico`).
