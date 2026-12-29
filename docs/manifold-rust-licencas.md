# Licenças da biblioteca manifold-rust (Juntar com curvas e furos)

Documento da entrega 2 do Juntar com curvas (de 5). Diz de onde vem a dependência nova, sob qual licença, quais pacotes entraram no `Cargo.lock` por causa dela e o que ainda falta para o crédito. Não é parecer jurídico.

Como foi feito: comparei o `Cargo.lock` de antes da dependência com o de depois (`git diff`), li o campo `license` e o `authors` de cada pacote nos `Cargo.toml` do registro local do Cargo (`~/.cargo/registry/src/*/<pacote>-<versão>/`) e conferi os arquivos `LICENSE*` e `NOTICE*` de cada um. Onde o pacote não traz o dado, está escrito "não consta no pacote".

## 1. manifold-rust (dependência direta)

- **O que é:** porte em Rust puro da biblioteca Manifold, para união, diferença e interseção de sólidos (com curvas e furos). Vai usar o Juntar do `crates/modelo_livre`. Nesta entrega ela ainda não é usada por nenhum código.
- **Versão:** **0.19.10**, fixada com `=0.19.10` no `Cargo.toml` do workspace. Subir de versão é decisão, com os testes do Juntar rodados de novo.
- **Autor e licença:** Lars Brubaker (campo `authors`), **Apache-2.0** (campo `license`). Repositório: https://github.com/larsbrubaker/manifold-rust.
- **Texto da licença:** o pacote traz `LICENSE` (Apache License 2.0).
- **Features:** `default-features = false`, e a feature `parallel` fica desligada. Ela é a única que liga o `rayon`: **o `rayon` não entra** no programa.
- **Plataforma:** dependência só fora do alvo `wasm32` (`crates/modelo_livre/Cargo.toml`, bloco `cfg(not(target_arch = "wasm32"))`). **Sem uso no iPad (wasm).**
- **Código do pacote:** `#![forbid(unsafe_code)]` no `lib.rs`.
- **Como entrou:** só como dependência do Cargo, sem cópia no repositório. Nenhum código da biblioteca foi copiado ou editado.

## 2. Pacotes novos no Cargo.lock

Comparação do `Cargo.lock` antes e depois da dependência: entraram **seis pacotes**, e uma linha nova na lista de dependências do `modelo_livre`. Nenhum pacote existente mudou de versão.

| Pacote | Versão | Licença (campo `license`) | Quem usa | Observação |
| --- | --- | --- | --- | --- |
| manifold-rust | 0.19.10 | Apache-2.0 | `modelo_livre` (direta, fora do wasm) | Ver seção 1. |
| clipper2-rust | 2.0.4 | BSL-1.0 | `manifold-rust` | Autor: Lars Brubaker. Traz `LICENSE` (Boost Software License 1.0). `forbid(unsafe_code)`. |
| dashu-int | 0.5.1 | MIT OR Apache-2.0 | `manifold-rust`, `dashu-ratio` | Autores: Jacob Zhong e Tomek Czajka. Sem `LICENSE*`; traz `NOTICE.md`, ver seção 4. |
| dashu-ratio | 0.5.1 | MIT OR Apache-2.0 | `manifold-rust` | Autor: Jacob Zhong. Sem `LICENSE*` no pacote. |
| dashu-base | 0.5.1 | MIT OR Apache-2.0 | `dashu-int`, `dashu-ratio` | Autor: Jacob Zhong. Sem `LICENSE*` no pacote. |
| num-modular | 0.6.5 | Apache-2.0 | `dashu-int` | Autor: não consta no pacote (não há campo `authors`). Traz `LICENSE` (Apache License 2.0). |

Nenhuma dependência nova é GPL, LGPL ou AGPL. Nenhuma tem licença sem definição.

## 3. Dependências transitivas que já estavam no lock

O `manifold-rust` e o `dashu-int` também declaram pacotes que já estavam no `Cargo.lock` por outras dependências. Eles não entram na lista de novos, e a licença é a mesma:

| Pacote | Versão no lock | Licença (campo `license`) | Quem usa a partir da nova |
| --- | --- | --- | --- |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | `manifold-rust`, `clipper2-rust`, `dashu-int`, `dashu-ratio` |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | `manifold-rust` (a versão 1.1.0 do lock é de outro pacote) |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | `dashu-int` |
| rustversion | 1.0.23 | MIT OR Apache-2.0 | `dashu-int`, `dashu-ratio` |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 | `dashu-int` |

## 4. Textos das licenças

- **manifold-rust:** `LICENSE` no pacote (Apache License 2.0).
- **clipper2-rust:** `LICENSE` no pacote (Boost Software License 1.0). A BSL-1.0 está na lista de licenças aceitas do `about.toml`.
- **num-modular:** `LICENSE` no pacote (Apache License 2.0).
- **dashu-base e dashu-ratio:** nenhum arquivo `LICENSE*` no pacote. Campo `license`: MIT OR Apache-2.0. Texto: não consta no pacote.
- **dashu-int:** nenhum arquivo `LICENSE*` no pacote. Traz `NOTICE.md`, que reproduz a licença MIT do ibig-rs (Copyright (c) 2020 Tomek Czajka). O próprio `NOTICE.md` diz que reproduz a licença do crate ibig-rs; não é o texto de licença do dashu-int. Ele entra no `LICENCAS-DE-TERCEIROS.txt` pelo `scripts/licencas/avisos-fixos.txt`, copiado inteiro (decisão do gerente, aditivo de 29/12/2026).
- **Aviso da Sun Microsystems:** as funções de seno e cosseno do manifold-rust (`src/math.rs`) são adaptadas do FreeBSD msun, e o comentário do arquivo traz o aviso de permissão da Sun Microsystems (SunPro), nas linhas 15 a 24. Esse aviso entrou no `scripts/licencas/avisos-fixos.txt` como bloco próprio, copiado por comando do pacote.
- **Varredura de copyright nos seis pacotes:** conferi as fontes, os documentos e os `LICENSE*` e `NOTICE*` atrás de avisos de copyright. Além dos autores dos pacotes (Lars Brubaker, Jacob Zhong, e Tomek Czajka no NOTICE do dashu-int) e do aviso da Sun, apareceram outros dois nomes que **não** entraram no `avisos-fixos.txt`: (a) "Copyright 2026 The Manifold Authors" no cabeçalho de `src/math.rs` do manifold-rust; (b) "Copyright Angus Johnson" com anos de 2010 a 2026 em 17 arquivos do clipper2-rust (o Clipper2 original, em BSL-1.0). O `LICENSE` do clipper2-rust não traz esse nome. Ver as pendências.
- **Escolha da licença:** como no caso da cavalier_contours, "MIT OR Apache-2.0" sai como **Apache-2.0**, porque a Apache-2.0 vem antes da MIT na lista do `about.toml`. Assim o texto completo da Apache-2.0 vai no arquivo, e o aviso de copyright da MIT não é exigido dentro do programa. Para os dashu, o texto da Apache-2.0 sairia do repositório de origem, se o cargo-about o buscar; isso não foi conferido, porque o `gerar.py` não foi rodado nesta entrega.

## 5. Pendências

- [x] Crédito na aba Créditos do instalador ("manifold-rust", "União de peças com curvas e furos", Apache-2.0), logo depois do SketchCraft. Feito nesta entrega (`crates/instalador/src/fluxo.rs`).
- [x] Linha na tela Sobre do programa, com autor e licença. Feita nesta entrega (`crates/app/ui/principal.slint`).
- [x] `manifold-rust` e `clipper2-rust` acrescentados a `NOMES_NO_PROGRAMA` do `scripts/licencas/gerar.py`, para o script exigir que apareçam em "Bibliotecas do programa".
- [x] O `NOTICE.md` do dashu-int entrou no `scripts/licencas/avisos-fixos.txt`, como bloco próprio, com o texto copiado inteiro (decisão do gerente no aditivo de 29/12/2026, dentro da aprovação "a biblioteca entra, com licença e créditos"). Os ajustes de `gerar.py` correspondentes: "Tomek Czajka" em `NOMES_NO_ARQUIVO` e "dashu-int" em `BIBLIOTECAS_COM_VERSAO_CITADA`.
- [ ] Texto da licença dos dashu-base e dashu-ratio: não consta no pacote. Conferir na geração do `LICENCAS-DE-TERCEIROS.txt` com o cargo-about 0.9.3 o que sai para eles.
- [ ] Rodar `scripts/licencas/gerar.py` com o cargo-about 0.9.3 e conferir o `LICENCAS-DE-TERCEIROS.txt`. Não foi rodado nesta entrega.
- [ ] Aviso do Cargo "unused dependency `manifold-rust`" em `crates/modelo_livre` até o Juntar passar a usar a biblioteca (próximo passo do Juntar).
- [ ] Pergunta ao gerente e ao Felipe (licença, não parecer): os avisos de copyright de "The Manifold Authors" (cabeçalho de `src/math.rs`) e de Angus Johnson (17 arquivos do clipper2-rust) entram ou não no `avisos-fixos.txt`? A BSL-1.0 do clipper2-rust manda manter os avisos de copyright nas cópias do código-fonte; a exceção para cópias só em código de máquina precisa ser conferida antes de decidir.
- [ ] Quando a biblioteca subir de versão: conferir o `Cargo.lock`, os campos `license`, os textos e os NOTICE de novo.
