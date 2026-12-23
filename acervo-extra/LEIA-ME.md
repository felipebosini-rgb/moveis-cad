# Acervo extra do Axiordos Arq

Esta pasta é o **pacote extra**: 75 objetos 3D (GLB) do conjunto Amazon Berkeley Objects, sob a licença **CC BY 4.0**. Ela permite uso comercial e redistribuição desde que cada obra leve o crédito: autor, título original com link, licença com link e a indicação do que foi alterado. O crédito vai junto com o objeto no manifesto (`acervo.json`) e no projeto (`.axarq`).

O pacote é separado do principal (`acervo/`) e do de objetos (`acervo-objetos/`), com versão própria (`acervo-extra-v…`) e teto próprio de 400 MiB. Os pacotes principal e de objetos não aceitam CC-BY.

Se esta pasta não estiver instalada, nada aparece no programa e nada quebra.

## Fonte e licença

- Fonte: Amazon Berkeley Objects (ABO), https://amazon-berkeley-objects.s3.us-east-1.amazonaws.com/index.html
- Licença: Creative Commons Attribution 4.0 International (CC BY 4.0), https://creativecommons.org/licenses/by/4.0/ . O texto integral está em `LICENCAS/CC-BY-4.0.txt`.

## Crédito

Crédito na forma que a fonte pede. Texto da fonte (README do conjunto, em inglês):

> Credit for the data, including all images and 3d models, must be given to: Amazon.com
>
> Credit for building the dataset, archives and benchmark sets must be given to: Matthieu Guillaumin (Amazon.com), Thomas Dideriksen (Amazon.com), Kenan Deng (Amazon.com), Himanshu Arora (Amazon.com), Jasmine Collins (UC Berkeley) and Jitendra Malik (UC Berkeley)

No manifesto, o campo `autor` de cada objeto é "Amazon.com". O campo `titulo_original` é "Amazon Berkeley Objects, modelo <código>".

Endereço de cada modelo original (padrão conferido nos 75 modelos):

`https://amazon-berkeley-objects.s3.us-east-1.amazonaws.com/3dmodels/original/<último caractere do código>/<código>.glb`

Exemplo: o código B075X43FD2 fica em `.../3dmodels/original/2/B075X43FD2.glb`.

## Aviso de alteração

Os modelos foram reempacotados para o programa. O que mudou em cada um está no campo `alterado` do manifesto. Em geral:

- a malha foi mantida, salvo em 7 casos em que foi reduzida para no máximo 40.000 triângulos (o campo `alterado` diz de quantos para quantos);
- o mapa de cor foi reduzido para 1024 px (de 4096 px em 46 objetos e de 2048 px em 29), recodificado em JPEG quando o original não era JPEG;
- os demais mapas do original (relevo, metal/rugosidade, oclusão e emissão, quando existiam) foram retirados, porque o programa não os usa;
- os nomes foram dados em português, a medida foi conferida com a listagem da fonte, e a miniatura foi gerada a partir do modelo.

## Arquivos

- `acervo.json`: o manifesto, com um item por objeto e o crédito de cada um.
- `release.json`: o nome, o endereço, o sha256 e o tamanho do ZIP da release `acervo-extra-v1`.
- `LICENCAS/CC-BY-4.0.txt`: o texto da licença.
- `objetos/` e o ZIP ficam fora do Git, como nos outros pacotes. O ZIP traz só `objetos/` (GLB e miniatura). Para instalar, extraia o ZIP nesta pasta e mantenha ao lado `acervo.json`, `LICENCAS/` e este `LEIA-ME.md`.
