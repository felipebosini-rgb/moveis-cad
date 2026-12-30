# Pintar no modelo livre

Como o Pintar aplica material nas faces, o que o arquivo guarda e o que a vista mostra. O código está em `crates/editor/src/sessao/pintar_livre.rs` (o clique e as frases), `crates/modelo_livre/src/pintar.rs` (a pintura e a faxina) e `crates/modelo_livre/src/veio.rs` (o veio).

## O que faz

- Dentro do modo de edição, a tecla B ou o botão "Aplicar material" liga o Pintar, e o painel da direita lista os materiais do projeto. O escolhido fica no balde. Com o balde vazio, o clique avisa e não muda nada. Numa superfície curva, o clique pinta a curva inteira.
- Clique numa face: ela recebe o material. Shift pinta a peça inteira. Alt copia para o balde o material da face.
- "Sem material" no balde tira a pintura da face.
- Esc sai do Pintar. O balde fica na sessão: sobrevive a fechar e abrir o modo, e não vai para o arquivo.
- "Do acervo…" (no painel do balde, com o Pintar ligado) abre a tela do acervo; "Pôr no balde do Pintar" traz o material para o projeto (um passo "Trazer <nome> do acervo") e o põe no balde. O desfazer da pintura mantém o balde; o desfazer do trazer tira o material e esvazia o balde.
- Cada pintura é um passo de desfazer. Alt não cria passo e não muda o modelo.
- Grupos: veja `modelo-livre-grupos.md`.

## Como o arquivo guarda

- A face cita o material pelo nome `mat-projeto:<id>` (`modelo::nome_do_material_do_projeto`). A entrada fica na tabela `materials` do modelo livre.
- A entrada leva uma cor de reserva: a cor que a vista usa para o material, atualizada a cada pintura. O painel do Pintar mostra a mesma cor. Ela sai de `cor_na_cena`, nesta ordem:
  1. a cor cadastrada no material (`cor`);
  2. sem cor cadastrada, mas com foto do catálogo que se pode ler: a média da foto, em luz linear, de volta para sRGB (`cor_media`);
  3. senão, a cor que o nome do material dá.
  O porquê da média em luz linear: a média dos bytes escurece, porque a tela não soma luz de forma proporcional ao byte. Meio preto e meio branco reflete metade da luz, que é o cinza 188 e não o 128.
- O arquivo segue o formato 28 (`modelo::VERSAO_FORMATO`).
- Faxina: depois de cada operação, saem da tabela as entradas `mat-projeto:` que nenhuma face cita. Entrada sem esse prefixo nunca sai. O desfazer devolve a entrada.

## Na vista

- Cor, foto e tamanho vêm do material do projeto, lidos ao montar a cena. Trocar um deles no projeto muda a face sem refazer a malha, porque a malha guarda a referência ao material e não a cor.
- Foto: em tamanho real, com a medida cadastrada no material (`aparencia.tamanho_mm`); sem ela, a do tipo de material (`vista3d::cena::tamanho_padrao_da_foto`). É a mesma regra da chapa.
- Material apagado do projeto: a face usa a aparência de reserva da malha (a cor de reserva).
- Piso e forro do cômodo têm cor fixa (`COR_PISO` e `COR_FORRO`, em `obra.rs`) e não mudam com o material.
- No iPad (`web`), a cena é montada sem as fotos (`CenaVista::montar`, sem imagens do catálogo): lá a face pintada continua com a cor do nome, como antes.
- A média de cada foto é calculada uma vez, ao abrir o projeto (`vista3d::cena::preparar_cores_das_fotos`) ou ao trazer o material, e fica guardada no cache do processo (`cor_media`) até fechar o programa.

## O veio

O veio é calculado a cada malha, a partir da geometria. Em face plana:

1. Ele corre pelo lado mais comprido do retângulo que envolve a face. Candidatos: o retângulo de menor área e os de área até 1,01 vez a menor, com direções diferentes (5°, módulo 90°).
2. Se todos os candidatos são quase quadrados em volta (lado maior até 1,2 vez o menor), a face é redonda: o veio segue a direção mais em pé do plano (Z; Y se a face está deitada).
3. Senão, vale o candidato com mais lados do contorno (em comprimento) alinhados com ele; se dois ou mais empatam (folga de 1%), o de menor lado maior. O triângulo retângulo segue o cateto, não a hipotenusa; o frontão largo segue a base.
4. No retângulo escolhido, o veio é o lado maior. Se ele é quase quadrado (até 1,02 vez o menor), vale a direção mais em pé entre as duas.
5. O sentido sai para cima (Z positivo); em face deitada, Y positivo.

Superfície dobrada (cilindro, arredondado): faces do mesmo material, do mesmo grupo e ligadas por aresta macia se desenrolam juntas, como papel de parede, sem emenda entre as facetas. A de maior área é a de partida. Face sem vizinha é sozinha.

## Limites

- Em cilindro baixo, com altura entre a largura da faceta e o diâmetro, o veio depende do número de lados do círculo.
- Componente (peça repetida) não se pinta: o clique avisa. Num grupo fechado, o resto é pintado e a frase diz que o componente ficou como estava.
- O veio sai da regra acima. Não há como girá-lo à mão.
- A pintura ainda não entra no orçamento.
