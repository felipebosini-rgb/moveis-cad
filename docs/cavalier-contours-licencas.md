# Licenças da biblioteca cavalier_contours (trajetória da saída para CNC)

Documento do PR 3 (trajetória neutra). Diz de onde vem a dependência nova, sob qual licença, quais pacotes entraram no `Cargo.lock` por causa dela e o que ainda falta para o crédito. Não é parecer jurídico.

Como foi feito: comparei o `Cargo.lock` de antes da dependência (commit `e417fce^`) com o de depois (commit `e417fce`), e li o campo `license` de cada pacote no código-fonte baixado pelo Cargo (`cargo metadata` e os `Cargo.toml` do registro local).

## 1. cavalier_contours (dependência direta)

- **O que é:** biblioteca em Rust para polilinhas 2D: deslocamento paralelo (contorno de fresa), operações booleanas (união, interseção, diferença) e áreas. Usada em `crates/fabricacao` para o caminho da fresa em torno das peças e dos recortes.
- **Versão:** **0.9.0** (o `Cargo.toml` do workspace pede `cavalier_contours = "0.9"`).
- **Autor e licença:** Buck McCready, **MIT OU Apache-2.0** (licença dupla: vale a escolha de quem usa). Campo `license` do `Cargo.toml` publicado.
- **Repositório de origem:** https://github.com/jbuckmccready/cavalier_contours
- **Features:** nenhuma extra. Usa o `default = []` da biblioteca, como o briefing autoriza.
- **Como entrou:** só como dependência do Cargo, sem cópia no repositório. Nenhum código da biblioteca foi copiado ou editado.

## 2. Pacotes novos no Cargo.lock

Comparação do `Cargo.lock` antes e depois da dependência: entraram **dois pacotes**. Nenhum pacote existente mudou de versão.

| Pacote | Versão | Licença (campo `license`) | Quem usa | Observação |
| --- | --- | --- | --- | --- |
| cavalier_contours | 0.9.0 | MIT OU Apache-2.0 | `fabricacao` (direta) | Ver seção 1. |
| static_aabb2d_index | 2.1.0 | MIT OU Apache-2.0 | `cavalier_contours` | Índice espacial de caixas, do mesmo autor. Depende de `num-traits`, que já estava no lock. |

## 3. Dependências transitivas que já estavam no lock

A `cavalier_contours` 0.9.0 declara também `ahash`, `num-traits` e `smallvec`. Os três já estavam no `Cargo.lock` por outros pacotes, então não entram na lista de novos. Para o crédito, a licença é a mesma:

| Pacote | Versão no lock | Licença |
| --- | --- | --- |
| ahash | 0.8.15 | MIT OU Apache-2.0 |
| num-traits | 0.2.19 | MIT OU Apache-2.0 |
| smallvec | 1.16.6 | MIT OU Apache-2.0 |

Nenhuma dependência nova é GPL, LGPL ou AGPL. Nenhuma tem licença sem definição.

## 4. Textos das licenças

- **static_aabb2d_index:** o pacote publicado traz `LICENSE-MIT` e `LICENSE-APACHE`.
- **cavalier_contours:** o pacote publicado **não traz arquivo de licença** (só o campo `license` do `Cargo.toml`). Na geração do `LICENCAS-DE-TERCEIROS.txt`, o cargo-about busca o texto no repositório de origem. Como a licença é "MIT OR Apache-2.0" e o `about.toml` põe Apache-2.0 antes de MIT, a biblioteca sai como **Apache-2.0**: o texto completo da Apache-2.0 vai no arquivo, no bloco "Licença: Apache License 2.0 (Apache-2.0)", junto das outras bibliotecas Apache.

## 5. Pendências

- [x] Acrescentar o crédito da cavalier_contours (e da static_aabb2d_index) na lista de créditos do instalador. Resolvido: a cavalier_contours está na aba Créditos (`crates/instalador/src/fluxo.rs`, "Trajetória da fresa", "MIT ou Apache-2.0"). A static_aabb2d_index não aparece na tela: ela está só no `LICENCAS-DE-TERCEIROS.txt`, gerado por `scripts/licencas/gerar.py`.
- [x] Incluir o texto da licença da cavalier_contours, já que o pacote publicado não o traz. Resolvido: ela sai como Apache-2.0 no `LICENCAS-DE-TERCEIROS.txt`, com o texto completo da Apache-2.0 (o cargo-about o buscou no repositório de origem). Não há bloco MIT para ela: "MIT OR Apache-2.0" usa a primeira licença aceita da lista do `about.toml`, que é Apache-2.0. A Apache-2.0 não exige o aviso de copyright dentro do binário, só o texto da licença e o NOTICE, se houver.
- [ ] Quando a biblioteca subir de versão: conferir o `Cargo.lock`, os campos `license` e os textos de novo.
