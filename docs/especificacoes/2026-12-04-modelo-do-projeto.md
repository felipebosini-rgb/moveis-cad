# Modelo do projeto e formato de arquivo

Aprovado pelo Felipe em 4 de dezembro de 2026. Documento de origem:
https://claude.ai/artifact/36kpSLwXRKjeUU3oqzA8Cn

Atualização (etapa 1 do Modo Arquitetura): a versão 2 do formato acrescenta níveis, cômodos, pisos e forros, a fase
da obra em paredes e aberturas e o nível opcional do ambiente. Detalhes em
[objetos de construção](2026-12-04-objetos-de-construcao.md).

O projeto é um conjunto de tabelas de objetos com identificador fixo (níveis, ambientes, paredes, aberturas, cômodos,
pisos, forros, móveis, chapas, ferragens, materiais e desenhos 2D). Toda alteração passa por um registro único, que serve ao desfazer, ao salvamento
automático e ao redesenho das vistas. O arquivo é um pacote único e aberto. Este documento é a base dos módulos de
chapas, CAD 2D, vista 3D e fabricação.

## Decisões

Escolhidas pelo Felipe, por card, em 4 de dezembro de 2026:

| Tema | Escolha |
| --- | --- |
| Onde fica o código | Repositório próprio e privado, separado do Marcenaria App |
| Edição por duas pessoas | Uma por vez agora, com a base pronta para sincronizar pela nuvem depois |
| Como o projeto é gravado | Arquivo único e aberto, com salvamento automático num arquivo ao lado |

Decisões técnicas da direção do projeto (podem ser revertidas pelo Felipe):

- **Um arquivo guarda a obra inteira.** O projeto tem vários ambientes (cozinha, quarto, banheiro), e o nome do ambiente
  é a etiqueta que o Marcenaria App usa para ratear o custo.
- **Medidas em milímetros, com o eixo Z para cima.** O arredondamento para 0,1 mm acontece num único ponto, na saída
  para a fábrica e para o orçamento.
- **Móvel paramétrico com ajuste manual preservado.** Mudar a largura do armário recalcula as chapas sem perder o furo
  ou o material que o usuário trocou à mão.
- **Chapas geradas ficam gravadas no arquivo.** Um projeto já enviado à fábrica não muda sozinho quando o programa é
  atualizado.
- **O projeto leva uma cópia dos materiais e ferragens que usa.** Abre em outro computador, e mudar o catálogo da
  empresa não altera projeto antigo.
- **O histórico de desfazer vale enquanto o projeto está aberto.** Versões nomeadas dentro do arquivo ("enviado ao
  cliente") ficam reservadas para depois do MVP.
- **O modelo já reserva lugar para o que SketchUp e Promob têm:** etiquetas e camadas, grupos, cenas com câmera salva,
  objetos de malha e, depois, sólidos livres e peças curvas.

## Produto para várias empresas

O programa será vendido a várias marcenarias, com fornecedores de corte e máquinas CNC diferentes (premissa do Felipe,
4 de dezembro de 2026). O modelo não muda de forma, e três pontos ficam explícitos:

- **O projeto é neutro.** Chapa e usinagem descrevem a peça (medida, face, posição, diâmetro, profundidade), nunca o
  comando de uma máquina ou o arquivo de um fornecedor.
- **Perfil de fabricação por empresa.** Cada empresa configura um ou mais perfis de saída (fornecedor ou máquina):
  formato do arquivo, nomes das camadas do DXF, colunas da lista de corte, ferramentas disponíveis e limites da
  máquina. O perfil mora na configuração da empresa, junto do catálogo, e o projeto só registra qual perfil foi usado
  em cada envio.
- **Nenhuma integração é obrigatória.** O Marcenaria App é uma das saídas de orçamento. O projeto guarda referências
  externas genéricas (sistema e código), em vez de um campo próprio do Marcenaria App, e a lista de corte sai em
  arquivo aberto para quem usa outro sistema.

Os perfis em si, e quais formatos entram primeiro, são assunto da etapa de fabricação e orçamento.

## Estrutura do modelo

Cada objeto tem um identificador que nunca muda e mora numa tabela do seu tipo. Um objeto aponta para outro pelo
identificador, nunca por posição na lista. É isso que permite desfazer, salvar aos poucos e sincronizar no futuro.

| Objeto | O que guarda | Pertence a |
| --- | --- | --- |
| Projeto | Nome, cliente, referências externas (sistema e código, por exemplo o Marcenaria App), versão do formato | Raiz |
| Nível | Nome, elevação do piso acabado, pé-direito, ordem de exibição (versão 2 do formato; ver [objetos de construção](2026-12-04-objetos-de-construcao.md)) | Projeto |
| Ambiente | Nome (etiqueta do orçamento), pé-direito, ordem de exibição, nível (opcional) | Projeto |
| Parede | Eixo (dois pontos na planta), espessura, altura, lado de referência, fase da obra (existente, demolir, construir) | Ambiente |
| Abertura | Tipo (porta, janela, vão), posição ao longo da parede, largura, altura, peitoril, sentido de abertura, fase da obra | Parede |
| Cômodo | Nome, nível, ambiente da marcenaria (opcional), contorno na planta, pé-direito próprio (opcional). Área e perímetro saem do contorno | Nível |
| Piso | Cômodo, acabamento, material, espessura, região própria (opcional), fase da obra | Cômodo |
| Forro | Cômodo, acabamento, material, altura, espessura, região própria (opcional), fase da obra | Cômodo |
| Móvel | Posição e rotação, receita paramétrica com os parâmetros, ajustes manuais, parede em que encosta (opcional) | Ambiente |
| Chapa | Papel (lateral, base, porta), comprimento, largura, espessura, material, sentido do veio, fita em cada uma das 4 bordas, posição dentro do móvel, origem (gerada ou manual) | Móvel |
| Usinagem | Furo, rasgo, rebaixo ou recorte, com face, posição, diâmetro ou largura e profundidade | Chapa |
| Ferragem aplicada | Item do catálogo, chapas que ela une, posição. As usinagens que ela exige são criadas por regra | Móvel |
| Objeto de malha | Modelo importado (glTF, OBJ, Collada, 3DS ou plugin do SketchUp), posição, dicas de chapa vindas do plugin | Ambiente |
| Material | Nome, tipo (chapa, fita, outro), espessura, tamanho da chapa inteira, se tem veio, textura e aparência, código para casar com o preço no Marcenaria App | Projeto (cópia do catálogo) |
| Ferragem de catálogo | Nome, código, unidade, regra de furação | Projeto (cópia do catálogo) |
| Desenho 2D | Documento no estilo DXF: camadas, tipos de linha, estilos, blocos, entidades, cotas e folhas | Ambiente ou projeto |
| Cena | Câmera salva, ambiente e etiquetas visíveis | Projeto |
| Etiqueta | Nome, cor, visível ou oculta. Qualquer objeto pode levar etiquetas | Projeto |
| Recurso | Textura ou malha guardada uma vez só, identificada pelo próprio conteúdo | Projeto |

Três regras ligam essas tabelas:

1. **Parede, abertura e móvel não são linhas do desenho 2D.** A planta e o 3D desenham os mesmos objetos. O desenho 2D
   livre (linhas, textos, cotas, hachuras) fica por cima, e uma cota pode se prender a um objeto pelo identificador.
2. **A chapa é a única fonte para lista de corte, DXF da peça e orçamento.** Nenhum módulo guarda cópia dela.
3. **O objeto de malha nunca vira chapa sozinho.** As dicas do plugin geram uma sugestão, e o usuário confirma a
   conversão.

## Móvel paramétrico

O móvel guarda uma receita (por exemplo "balcão de 2 portas") com seus parâmetros, e as chapas são calculadas a partir
dela. O usuário mexe nos parâmetros ou direto numa chapa, e as duas coisas convivem.

- **Chave estável.** Cada chapa gerada tem uma chave dada pela receita ("lateral esquerda", "prateleira 2"). Ao
  recalcular, a chapa com a mesma chave mantém o identificador, as etiquetas e os ajustes.
- **Ajuste manual.** Trocar o material de uma porta, acrescentar um furo ou mudar uma medida fica gravado como ajuste
  sobre aquela chave e é reaplicado depois de cada recálculo.
- **Ajuste órfão.** Se a receita deixa de gerar a chapa ajustada (a prateleira 3 some quando o móvel encolhe), o ajuste
  fica guardado e o programa avisa. Nada é apagado em silêncio.
- **Móvel livre.** Um móvel sem receita tem só chapas manuais. É o caminho para peças fora do padrão e para o que vem
  convertido do SketchUp.
- **Ferragem.** A ferragem aplicada gera as usinagens pela regra do catálogo. Mover a dobradiça move os furos, e o
  usuário nunca edita furo de ferragem solto.

As receitas em si (balcão, aéreo, torre) e as regras de furação pertencem ao núcleo de chapas. Aqui ficam definidos só
o lugar delas no modelo e a regra de chave e ajuste.

## Materiais e ferragens

O catálogo da empresa fica fora do projeto, e o projeto copia para dentro cada item que usa.

- **Catálogo da empresa.** Chapas, fitas e ferragens cadastradas uma vez, num arquivo na pasta de dados do usuário. No
  MVP ele é preenchido por planilha, e depois pode vir do Marcenaria App.
- **Cópia no projeto.** Cada item usado entra no arquivo com o código do catálogo e a revisão. O projeto abre em
  qualquer computador e não muda quando o catálogo muda.
- **Atualizar é uma ação do usuário.** O programa mostra o que mudou no catálogo e ele decide se aplica ao projeto.
- **Preço não mora no projeto.** O projeto leva código e nome do material. O preço continua vindo das notas de compra
  no Marcenaria App.

### Campos acrescentados depois (compatíveis com arquivos antigos)

Todos têm valor padrão ao abrir e o valor padrão não é gravado, então arquivo antigo abre igual.

- **`Movel::numero`.** Número fixo do móvel no projeto (1, 2, 3...), usado na numeração das peças da fábrica
  (`C-03-12`: ambiente, móvel, peça). `0` = ainda sem número (arquivo antigo); a transação
  `numerar_moveis_sem_numero` dá o número. Nunca é reaproveitado, nem quando o móvel é apagado.
- **`Meta::proximo_numero_movel`.** Contador que dá o número ao móvel novo. Só cresce. Padrão `1`. A validação exige
  `>= 1` e maior que o número de todo móvel.
- **`ItemFerragem::conferido_em`.** Quem conferiu as medidas da regra de furação do item e quando (padrão: ninguém). Sem
  conferência, a verificação `FB009` do pacote `fabricacao` bloqueia só as saídas de usinagem (DXF...), não a lista
  nem o orçamento. Mudar qualquer medida da regra apaga a conferência.
- **`ItemFerragem::pecas_por_unidade`.** Quantas ferragens aplicadas formam **um kit indivisível** de compra (2 para a
  corrediça vendida em "par"; padrão `1`). Não serve para pacote ou caixa de venda (isso é preço unitário e embalagem,
  assunto do Marcenaria App). A lista de compras arredonda **por ambiente**:
  `ceil(aplicadas / pecas_por_unidade)`, porque um kit não se divide entre ambientes. Zero é recusado na validação
  (`PecasPorUnidadeZero`).

## Desfazer e refazer

Toda alteração do modelo passa por uma transação, que anota o estado de cada objeto antes e depois. Desfazer é aplicar
essas anotações ao contrário.

- **Um passo por ação do usuário.** Arrastar um móvel gera centenas de movimentos e um único passo de desfazer. Mudar a
  largura de um armário desfaz junto todas as chapas recalculadas.
- **Sem código de desfazer por comando.** A transação compara antes e depois sozinha. Um comando novo ganha desfazer
  sem trabalho extra e sem risco de esquecer um caso.
- **O mesmo registro serve a três usos.** A planta e o 3D redesenham só o que mudou, o salvamento automático grava só a
  diferença, e a sincronização pela nuvem, no futuro, envia esse mesmo registro.
- **Limites.** O histórico vive na memória enquanto o projeto está aberto, com teto configurável (proposta: 200
  passos). Navegar a câmera e selecionar não entram no histórico.
- **Validação antes de gravar.** A transação recusa o que deixaria o modelo inválido, como abertura sem parede ou chapa
  apontando para material que não existe.

## Arquivo do projeto

O projeto é um único arquivo compactado (ZIP com extensão própria, a definir junto com o nome do produto), com os dados
em JSON legível e as texturas e malhas dentro.

| Dentro do arquivo | Conteúdo |
| --- | --- |
| `manifesto.json` | Nome do formato, versão do formato, versão do programa que gravou, datas, identificador do projeto |
| `projeto.json` | Todas as tabelas do modelo, menos os desenhos 2D |
| `desenhos/<id>.json` | Um arquivo por desenho 2D, para a planta grande não pesar no resto |
| `recursos/<hash>.<ext>` | Texturas e malhas (.glb), cada uma gravada uma vez só |
| `miniatura.png` | Imagem de prévia para o Windows e para a lista de projetos |

- **Salvar sem risco.** O programa grava num arquivo temporário na mesma pasta, confere, e só então troca pelo
  definitivo. O arquivo anterior fica como cópia de segurança (`.bak`). Funciona em pasta do OneDrive ou do Google
  Drive.
- **Salvamento automático.** A cada alteração, o registro da transação é acrescentado a um arquivo de recuperação ao
  lado do projeto. Se o programa ou a luz cair, ao reabrir ele oferece recuperar o trabalho. Ao salvar, o arquivo de
  recuperação é zerado.
- **Um editor por vez.** Um arquivo de trava ao lado do projeto avisa quando outra pessoa já está com ele aberto na
  rede.
- **Versão do formato.** O número sobe a cada mudança de estrutura, e o programa converte arquivos antigos passo a
  passo ao abrir. Arquivo mais novo que o programa é recusado com mensagem clara, sem tentar abrir pela metade.
  Versões até hoje: 1 (inicial), 2 (objetos de construção), 3 (o desenho 2D troca o texto opaco pelo documento do
  CAD 2D), 4 (pranchas, etapa 6A do CAD 2D: as tabelas `vistas` e `pranchas`, vazias na conversão 3 → 4, e os campos
  opcionais novos da janela, dos dados gerais e do dono do desenho) e 5 (núcleo de chapas: a opção "Sem fundo", decisão
  F4, `Fundo::SemFundo`, `{"tipo": "sem_fundo"}`; o pistão da frente basculante, `Frente.pistao`,
  `TipoFerragem::Pistao` e `RegraFuracao::Pistao`; e a folga de encaixe do padrão construtivo, `folga_de_encaixe`). A
  conversão 4 → 5 (a "conversão do sem fundo, do pistão e da folga de encaixe", `de_4_para_5`) só sobe o número, porque
  tudo o que a versão 5 acrescenta é aditivo (campo ausente vale o padrão ao ler); a versão sobe para um programa antigo
  recusar o arquivo novo com o aviso de versão mais nova em vez de falhar no meio da leitura. O diário de recuperação de
  versão antiga é convertido na memória pela mesma cadeia, a partir da versão 3.
- **Leitura por outros sistemas.** O Marcenaria App, que é em Node, consegue abrir o ZIP e ler o JSON sem biblioteca
  especial. Isso abre caminho para ler o custo direto do arquivo, além do CSV.
- **Se o tamanho pesar.** O JSON pode ser trocado por um formato binário equivalente sem mudar o modelo, só subindo a
  versão do formato.

## Organização do código em Rust

Um workspace com um pacote por módulo da arquitetura. Esta especificação define os dois primeiros.

| Pacote | Responsabilidade | Depende de |
| --- | --- | --- |
| `modelo` | Tipos, tabelas, transação, desfazer, validação. Sem leitura de disco e sem interface | Nada do projeto |
| `arquivo` | Gravar e abrir o pacote, recuperação, trava, conversão entre versões | `modelo` |
| `chapas` | Receitas, regras de furação, verificações de fabricação | `modelo` |
| `cad2d` | Entidades 2D, edição, DXF | `modelo` |
| `importador` | glTF, OBJ, Collada, 3DS, arquivo do plugin | `modelo` |
| `fabricacao` | Lista de corte, etiquetas, DXF por peça, arquivo do orçamento | `modelo`, `chapas`, `cad2d` |
| `vista3d`, `app` | wgpu e Slint | Todos |

Esboço dos tipos centrais, para os programadores partirem dele:

```rust
/// Identificador fixo e tipado: não deixa confundir chapa com parede.
pub struct Id<T>(Uuid, PhantomData<T>);

pub struct Projeto {
    pub meta: Meta,
    pub niveis: Tabela<Nivel>,
    pub ambientes: Tabela<Ambiente>,
    pub paredes: Tabela<Parede>,
    pub aberturas: Tabela<Abertura>,
    pub comodos: Tabela<Comodo>,
    pub pisos: Tabela<Piso>,
    pub forros: Tabela<Forro>,
    pub moveis: Tabela<Movel>,
    pub chapas: Tabela<Chapa>,
    pub ferragens: Tabela<FerragemAplicada>,
    pub malhas: Tabela<ObjetoMalha>,
    pub materiais: Tabela<Material>,
    pub itens_ferragem: Tabela<ItemFerragem>,
    pub desenhos: Tabela<Desenho2D>,
    pub cenas: Tabela<Cena>,
    pub etiquetas: Tabela<Etiqueta>,
    pub recursos: Tabela<Recurso>,
}

pub struct Movel {
    pub ambiente: Id<Ambiente>,
    pub posicao: Transformacao,
    pub receita: Option<Receita>,      // None = móvel livre
    pub ajustes: Vec<Ajuste>,          // por chave de chapa
    pub encostado_em: Option<Id<Parede>>,
}

pub struct Chapa {
    pub movel: Id<Movel>,
    pub origem: Origem,                // Gerada { chave } | Manual
    pub papel: Papel,
    pub comprimento: Mm,
    pub largura: Mm,
    pub espessura: Mm,
    pub material: Id<Material>,
    pub veio: Veio,                    // Comprimento | Largura | Indiferente
    pub fitas: [Option<Id<Material>>; 4],
    pub usinagens: Vec<Usinagem>,
    pub posicao: Transformacao,        // dentro do móvel
}

pub enum Usinagem {
    Furo { face: Face, x: Mm, y: Mm, diametro: Mm, profundidade: Mm, origem: OrigemUsinagem },
    Rasgo { face: Face, de: Ponto2, ate: Ponto2, largura: Mm, profundidade: Mm },
    Rebaixo { face: Face, contorno: Vec<Ponto2>, profundidade: Mm },
    Recorte { contorno: Vec<Ponto2> },
}

/// Único caminho para alterar o projeto.
impl Projeto {
    pub fn transacao<R>(&mut self, nome: &str,
        f: impl FnOnce(&mut Tx) -> Result<R, Erro>) -> Result<(R, Registro), Erro>;
}
pub struct Historico { /* desfazer(), refazer(), limite */ }
```

Regras para quem implementar: nomes em português sem acento; nenhum `unsafe` em `modelo` e `arquivo`; todo tipo gravado
tem teste de ida e volta (grava, abre, compara); e um arquivo de exemplo de cada versão do formato fica guardado nos
testes para provar que versões antigas continuam abrindo.

## Caminhos considerados

| Tema | Alternativas descartadas | Motivo |
| --- | --- | --- |
| Desfazer | Cada comando escreve o seu próprio desfazer; copiar o projeto inteiro a cada passo | O primeiro multiplica código e erros a cada comando novo. O segundo pesa em projeto com texturas e não informa às vistas o que mudou |
| Arquivo | Banco SQLite; pasta com arquivos soltos | O SQLite é fechado para outros programas e frágil em pasta sincronizada. A pasta é ruim de enviar |
| Móvel | Só paramétrico, como biblioteca fechada; "explodir" o móvel para editar e perder a receita | O primeiro não atende peça fora do padrão. No segundo, depois de explodir, mudar a largura vira retrabalho manual |
| Chapas geradas | Recalcular tudo ao abrir o arquivo | Uma atualização do programa poderia mudar um projeto já enviado à fábrica |
| Catálogo | Projeto só aponta para o catálogo da empresa | O arquivo não abriria fora da empresa e mudaria sozinho com o catálogo |
| Identificadores | Posição na lista; número sequencial | Quebram com desfazer e impedem juntar alterações de duas máquinas no futuro |

## Fica para as próximas etapas

- **Núcleo de chapas e ferragens:** as receitas, as regras de furação, o conteúdo exato de `Receita`, `Ajuste` e
  `Papel`, e se a medida de chapa precisa de número inteiro em vez de decimal.
- **Reescrita do CAD 2D:** o conteúdo de `Desenho2D`, espelhando o documento do CAD-Consultoria, e como a cota se
  prende a parede e móvel.
- **Vista 3D e interface:** seleção, câmera e como as vistas consomem o registro de alterações.
- **Fabricação e orçamento:** o arquivo para o Marcenaria App e a leitura direta do projeto por ele.
- **Pendências do Felipe:** nome do produto (define a extensão do arquivo e o nome do repositório) e o formato que o
  fornecedor de corte aceita.
