# Dados de teste da biblioteca manifold-rust

Origem: pasta `src/testdata/` da biblioteca manifold-rust, versão 0.19.10 (licença Apache-2.0). Os arquivos foram copiados
sem mudança (conferidos byte a byte com a versão 0.19.10).

Para que servem: provar que o Juntar recusa os defeitos conhecidos da biblioteca, em vez de devolver uma peça errada.

- `minkowski-641145-union-a.txt` e `minkowski-641145-union-b.txt`: duas peças com aba de espessura zero (defeito 1).
  Usados por `d1_solido_perdido_ao_lado_de_aba_e_recusado`, em `src/uniao_exata_defeitos.rs`.
- `nary-union-abutting-tools.txt`: oito sólidos que se encostam em cadeia (defeito 2). Formato: a quantidade de sólidos na
  primeira linha e, para cada sólido, o cabeçalho (vértices e triângulos), os vértices e os triângulos.
  Usado por `d2_oito_pecas_que_se_encostam`, em `src/uniao_exata_defeitos.rs`.

Os arquivos são de terceiros (Apache-2.0). Não alterar: os testes dependem do conteúdo exato.
