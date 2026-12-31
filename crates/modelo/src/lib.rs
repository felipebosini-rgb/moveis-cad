//! Modelo do projeto do Axiordos Arq: tipos, tabelas, transação, desfazer e validação.
//!
//! Sem leitura de disco e sem interface. Especificação: "Modelo do projeto e formato de
//! arquivo" e `docs/especificacoes/2026-12-04-nucleo-de-chapas.md`.
//!
//! # Visão geral
//!
//! - O [`Projeto`] é um conjunto de [`Tabela`]s de objetos com identificador fixo
//!   ([`Id`]). Um objeto aponta para outro pelo identificador, nunca por posição.
//! - **O único caminho para alterar é [`Projeto::transacao`].** A transação anota o estado
//!   de cada objeto antes e depois, valida o projeto ao final e devolve um
//!   [`Registro`]. O desenho 2D que continua existindo vai no registro só como diferença
//!   ([`AlteracaoDesenho`]), e a validação confere dele só o que mudou ([`Projeto::validar`] é a
//!   completa). Se algo falhar (erro, validação ou pânico), o projeto volta exatamente
//!   ao estado anterior. Dentro da transação, a leitura é por uma [`VistaProjeto`], que não
//!   vira um `Projeto`.
//! - O [`Historico`] guarda registros para desfazer e refazer (com grupos: um arrasto é um
//!   passo só); [`Projeto::aplicar`] reaplica um registro (refazer, recuperação,
//!   sincronização).
//!
//! - A junção de paredes (faces, esquadria, encosto e nó de três paredes) fica em [`juncao`]: a
//!   planta do `cad2d` e o 3D usam a mesma conta.
//!
//! # Medidas e eixos
//!
//! - Medida de chapa e de usinagem: [`Medida`], inteiro em micrômetros, gravado em mm
//!   decimais no JSON.
//! - Posição e rotação no espaço, paredes, planta e malhas: `f64` em milímetros, com o eixo
//!   Z para cima ([`Transformacao`]).
//! - Convenção local da chapa, das faces e das bordas: módulo [`usinagem`].
//!
//! # JSON
//!
//! Tudo o que é gravado deriva `Serialize`/`Deserialize`. Nomes de campo em `snake_case`,
//! em português. Tabelas são objetos com o UUID em texto como chave.
//!
//! Enums:
//!
//! - **Só de casos simples** (nenhuma variante tem dados) viram texto: `"principal"`,
//!   `"comprimento"`, `"minifix_cavilha"`.
//! - **Com pelo menos uma variante com dados** viram objeto com a variante num campo de
//!   etiqueta: `tipo` (ou `modelo` na [`RegraFuracao`], `tabela` na [`Alteracao`]). As
//!   variantes **sem** dados desses enums também viram objeto, só com a etiqueta. Os campos
//!   com nome da variante vão ao lado da etiqueta (`{"tipo": "travessas", "largura": 80.0}`);
//!   quando a variante carrega um valor sem nome, ele vai em `valor`. Exemplo, o [`Papel`]
//!   da chapa: `{"tipo": "lateral_esquerda"}` e `{"tipo": "outro", "valor": "Nicho"}` —
//!   nunca o texto solto `"lateral_esquerda"`.
//!
//! Campos desconhecidos são ignorados ao abrir (não há `deny_unknown_fields`).
//!
//! **Números decimais (`f64`).** Todo `f64` finito precisa voltar do JSON exatamente igual
//! (bit a bit), senão abrir e gravar de novo muda o projeto. O `serde_json` só garante isso
//! com a *feature* `float_roundtrip`, ligada na dependência do espaço de trabalho; **o futuro
//! pacote `arquivo` (e qualquer outro leitor do projeto em Rust) precisa ler com essa
//! feature ligada**. O teste `ida_e_volta::f64_arbitrario_volta_igual` confere.
#![forbid(unsafe_code)]

mod ajuste;
mod ambiente;
mod apresentacao;
mod aviso;
mod catalogo;
mod chapa;
mod chave;
mod comodo_de_paredes;
mod construcao;
mod desenho2d;
mod diferenca;
mod eletroduto;
mod erro;
mod geometria;
mod historico;
mod id;
mod indice_de_blocos;
pub mod juncao;
mod livre;
mod malha;
mod medida;
mod movel;
mod numeracao;
mod objeto;
mod padrao;
mod ponte;
mod prancha;
mod projeto;
mod receita;
mod regiao;
mod registro;
mod sugestao_eletroduto;
mod tabela;
mod tamanho;
mod transacao;
pub mod usinagem;
mod validacao;
mod vista;

pub use ajuste::{Ajuste, Alvo, Campo, Mudanca, Valor};
pub use ambiente::{
    Abertura, Ambiente, DetalheDaEsquadria, FaceParede, LadoReferencia, Parede, SentidoAbertura,
    TipoAbertura, TipoDeFolha,
};
pub use apresentacao::{
    Camera, Cena, Desenho2D, DonoDesenho, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_COTA,
    ETIQUETA_A_DEFINIR_NIVEL, ETIQUETA_A_DEFINIR_PATAMAR, ETIQUETA_A_DEFINIR_PE_DIREITO,
    ETIQUETA_A_DEFINIR_PEITORIL, ETIQUETA_RECONHECIDO_DO_DWG, ETIQUETA_VEIO_DO_REVIT, Etiqueta,
    MotivoAConferir, OrigemDesenho, PREFIXO_A_CONFERIR, Projecao,
};
pub use aviso::{AvisoAceito, RefObjeto};
pub use catalogo::{
    AparenciaMaterial, CODIGO_A_DEFINIR, CODIGO_A_DEFINIR_DESENHO, CODIGO_A_DEFINIR_FUNDO,
    Conferencia, FaixaQuantidade, FixacaoDeCanto, FixacaoTrilho, FormaFerragem, ItemFerragem,
    LadoDeReferencia, MapasMaterial, Material, OrigemAcervo, PLANOS_MAXIMOS_DO_TRILHO,
    PLANOS_MINIMOS_DO_TRILHO, PadraoMaterial, PerfilPuxador, ProfundidadeTambor,
    ReferenciaDeProfundidade, RegraCavilha, RegraCorredicaTelescopica, RegraDobradicaCaneco,
    RegraDobradicaDeLigacao, RegraFerragemDeCanto, RegraFuracao, RegraMinifix,
    RegraParafusoMontagem, RegraPistao, RegraPuxador, RegraSuporteCabideiro,
    RegraSuportePrateleira, RegraTrilho, RegraTuboCabideiro, TabelaQuantidade, TipoFerragemDeCanto,
    TipoMaterial,
};
pub use chapa::{Chapa, Fitas, Veio};
pub use chave::{ChapasDaFerragem, Chave, ChaveFerragem, Origem, Papel, TipoFerragem};
pub use comodo_de_paredes::detectar_contornos_de_paredes;
pub use construcao::{
    Agua, ApoioDoPonto, AvisoEscada, COMPRIMENTO_MAXIMO_DO_TRECHO_MM,
    COMPRIMENTO_MINIMO_DO_TRECHO_MM, CURVAS_MAXIMAS_DO_CANO, CalculoEscada, CaminhoDaEscada,
    CaminhoDoCano, Cobertura, Comodo, ESPESSURA_LAJE_MAX_MM, ESPESSURA_LAJE_MIN_MM, Escada,
    EscadaResolvida, FamiliaDoPonto, Fase, Forro, Laje, LanceResolvido, MAX_ABERTURAS_POR_LAJE,
    MedidaTravada, Nivel, PatamarResolvido, PerfilPilar, Pilar, Piso, Ponto, SentidoDoCano,
    TipoDeEscada, TipoDePonto, TrechoDoCano, Viga, calcular_escada, motivo_de_cano_invalido,
    podem_ser_ligados, ponto_no_poligono, resolver_escada,
};
pub use desenho2d::{
    Arco, Atributo, Bloco, BordaHachura, COR_POR_BLOCO, COR_POR_CAMADA, Camada, Chamada, Circulo,
    ContornoHachura, Cota, DefinicaoAtributo, Documento2D, ESPESSURA_PADRAO, ESPESSURA_POR_BLOCO,
    ESPESSURA_POR_CAMADA, Entidade2D, EstiloCota, EstiloTexto, Folha, Forma2D, GrupoDxf, Hachura,
    Insercao, Janela, LigacaoCota, LigacaoObjeto, Linha, LinhaPadrao, Polilinha, Ponto2D, PontoCad,
    Propriedades, ReferenciaObjeto, Solido, Texto, TextoMultilinha, TipoCota, TipoLinha,
    VariavelCota, VerticePoli, Vetor3D, mesmo_nome,
};
pub use diferenca::{
    AlteracaoDesenho, AlteracaoModeloLivre, Alterado, Celula, DeltaBloco, DeltaFolha,
    DiferencaDocumento, DiferencaLista, Elemento, Inserido, Removido, SecaoInteira, Troca,
};
pub use eletroduto::{
    Eletroduto, EstadoDoEletroduto, PercursoDoEletroduto, comodo_do_ponto, nivel_do_ponto,
    posicao_do_ponto_em_planta,
};
pub use erro::{Erro, MotivoCamadaAtual, TipoEsperado};
pub use geometria::{
    COORDENADA_MAXIMA, DefeitoPoligono, MAX_PONTOS_CONTORNO, PontoPlanta, TOLERANCIA_POLIGONO,
    TOLERANCIA_ROTACAO, Transformacao, area_com_sinal, area_poligono, perimetro_poligono,
    poligono_contido_em, poligono_convexo, poligono_simples, poligonos_se_sobrepoem,
};
pub use historico::{Historico, LIMITE_BYTES_PADRAO, LIMITE_PADRAO};
pub use id::Id;
pub use indice_de_blocos::{
    BlocoDoArquiteto, ConflitoDeMarca, ErroDoIndice, IndiceDeBlocos, MAX_BLOCOS_DO_INDICE,
    MAX_BYTES_DO_INDICE, MAX_CARACTERES_DO_BLOCO, MAX_PONTOS_DO_CONTORNO, MaterialDoBloco,
    VERSAO_DO_INDICE,
};
pub use livre::{
    FORMATO_GEOMETRIA_LIVRE, GeometriaLivre, MAX_BYTES_DO_MODELO_LIVRE,
    MAX_BYTES_DOS_MODELOS_LIVRES, MAX_ELEMENTOS_DO_MODELO_LIVRE, MAX_PROFUNDIDADE_DO_MODELO_LIVRE,
    ObjetoLivre, PREFIXO_DO_MATERIAL_DO_PROJETO, Secao, ValorLivre, material_do_projeto_pelo_nome,
    nome_do_material_do_projeto,
};
pub use malha::{
    AberturaDaLavadora, AcabamentoDoObjeto, ArquivoRecebido, ChaveDoLaudo, CreditoDoObjeto,
    DefeitoParametrico, DicasChapa, Eixo, FOLGA_MAXIMA_MM, FOLGA_MINIMA_MM, FormaDaCuba,
    ImpressaoDaParte, LIMITE_ALTERADO_DO_CREDITO, LIMITE_AVISO_DO_CREDITO, LIMITE_NOME_DO_ARQUIVO,
    LIMITE_TEXTO_DO_CREDITO, LIMITE_URL_DO_CREDITO, MAX_CODIGOS_QUARENTENA, MAX_PARTES_OCULTAS,
    MM_POR_UNIDADE_MAXIMO, MM_POR_UNIDADE_MINIMO, MontagemDaTorneira, ObjetoMalha,
    ObjetoParametrico, ParteDaMalha, PortasDaGeladeira, Quarentena, Recurso,
    TRECHO_MALHA_CORRIGIDA, TRECHO_MALHA_SIMPLIFICADA, TRECHO_PARTES_REMOVIDAS,
    TRECHO_TEXTURAS_REDUZIDAS, TipoParametrico, bocas_aceitas, caractere_proibido_no_credito,
    credito_de_valor, folga_aplicavel, limites_do_tipo,
};
pub use medida::{Medida, Ponto2, Ponto3, UM_POR_MM};
pub use movel::{BancadaVisual, ESPESSURA_BANCADA_PADRAO_MM, FerragemAplicada, Movel};
pub use numeracao::{
    letra_do_ambiente, medida_exata, nome_da_ferragem, nome_da_peca_no_movel, numero_da_peca,
    numero_do_movel, peca_numerada,
};
pub use objeto::{Alteracao, IdQualquer, NomeTabela, Objeto};
pub use padrao::{
    BordasComFita, BordasDePainel, ConstrucaoGaveta, FixacaoFundoGaveta, Folgas, FolgasPrateleira,
    Fundo, ItensPadrao, JuncaoCaixa, Limites, Montagem, PadraoConstrutivo, PadraoCorrer,
    PosicaoPuxador, PuxadorGaveta, PuxadorPorta, RegraFita, VaoMaximoPrateleira,
};
pub use ponte::{
    AlvoDaJustificativa, AprovacaoDaPonte, EXTENSAO_DO_INDICE, ItemDaPonte, JustificativaDaPonte,
    MAX_CARACTERES_DA_PESSOA, MAX_CARACTERES_DO_TEXTO_DA_PONTE, MAX_REMESSAS, MovelAprovado,
    RefBloco, Remessa, RemessaAprovada, TipoDeDiferenca,
};
pub use prancha::{
    AREA_UTIL_MINIMA, CAMPO_ORIGEM_CADERNO_MOVEIS, CAMPOS_DO_CARIMBO_PADRAO, CampoAutomatico,
    CampoDoCarimbo, Carimbo, FormatoDaPrancha, MARGEM_ESQUERDA_NBR_10068, MAX_CAMPOS_LIVRES,
    MAX_CARACTERES_DA_REVISAO, MAX_CARACTERES_DO_CAMPO, MAX_PRANCHAS, MargensDaPrancha,
    ModeloDoCarimbo, Orientacao, OrigemDoCampo, PAPEL_LADO_MAXIMO, PAPEL_LADO_MINIMO, Prancha,
    SerieDePapel, data_valida, valores_automaticos, vistas_da_prancha, vistas_do_desenho,
};
pub use projeto::{
    CeuDoProjeto, MAX_CARACTERES_DO_CEU, Meta, Projeto, VERSAO_FORMATO, VistaProjeto,
};
pub use receita::{
    ANGULO_MAXIMO_DA_FRENTE_DIAGONAL, ANGULO_MINIMO_DA_FRENTE_DIAGONAL, AVANCO_FRONTAL_MAXIMO_MM,
    Acabamentos, Arremate, Base, Caixa, Canto, ConstrucaoDoGaveteiro, ConstrucaoEfetiva, Conteudo,
    FOLGA_MAXIMA_DO_ARREMATE_LATERAL_MM, FOLGA_MAXIMA_DO_ARREMATE_SUPERIOR_MM,
    FOLGA_MINIMA_DO_ARREMATE_MM, FOLHAS_MAXIMAS, FOLHAS_MINIMAS, FolhasDeCorrer, Frente, Item,
    LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA, Lado, LadoDoArremate, LadoDoTamponamento, LadoPorta,
    MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO, MontagemCorrer, PROFUNDIDADE_MAXIMA_VAOS, Parte,
    Passa, REGUA_MAXIMA_MM, RETORNO_MAXIMO_DO_ARREMATE_MM, RETORNO_PADRAO_DO_ARREMATE, Receita,
    RecusaDoArremate, RecusaDoDiagonal, RecusaDoTamponamento, SOBRA_MAXIMA_DO_ARREMATE_MM,
    SOBRA_PADRAO_DO_ARREMATE, Sentido, Sobreposicao, T_MINIMO_DO_DIAGONAL, TRECHOS_MAXIMOS,
    Tamanho, Tampo, Tamponamento, TipoDeCanto, TipoFrente, Trecho, Vao, lados_de_canto,
    lados_de_passagem, motivo_de_canto_invalido, nome_do_trecho, recusa_do_arremate,
    recusa_do_diagonal, recusa_do_tamponamento,
};
pub use regiao::{contorno_simples, linhas_da_regiao, partes_da_regiao, tem_area_comum};
pub use registro::{Entrada, Registro};
pub use sugestao_eletroduto::{flecha_padrao, sugerir_eletrodutos};
pub use tabela::Tabela;
pub use transacao::Tx;
pub use usinagem::{Borda, Dimensoes, Face, OrigemUsinagem, Usinagem};
pub use uuid::Uuid;
pub use vista::{
    ConteudoDaMarcenaria, ConteudoDaPlanta, DefinicaoDeVista, DirecaoCardeal, ESCALAS_NORMALIZADAS,
    EscalaDaVista, EscopoDaVista, LadoDoOlhar, MAX_CARACTERES_DO_NOME, MAX_VISTAS,
    MODULO_MAXIMO_MM, MODULO_MINIMO_MM, TipoDaVista,
};
