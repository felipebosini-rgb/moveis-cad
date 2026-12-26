//! A parede que o projeto já tem e o arquivo traz de novo: se ela mudou, e o que fazer quando o início e o fim
//! vêm trocados.
//!
//! A posição da abertura conta a partir do início da parede, e a dobradiça e o lado para onde a folha abre contam
//! do lado de referência dela (ver `modelo::SentidoAbertura`). Os três mudam de valor quando a parede é escrita ao
//! contrário, sem nada mudar na obra. Aqui a parede do arquivo é reescrita no sentido da do projeto, com as
//! aberturas dela, e o sentido que a pessoa deu à porta é convertido quando o lado de referência troca de face.

use modelo::{Abertura, LadoPorta, LadoReferencia, Parede, PontoPlanta, SentidoAbertura};

use super::geom::proximo;

/// Cosseno do ângulo entre duas paredes abaixo do qual uma é a outra escrita ao contrário (até uns 8 graus de
/// diferença). Uma parede que só girou no arquivo novo fica com o sentido dele.
const COSSENO_DA_INVERTIDA: f64 = -0.99;

/// Direção unitária do início ao fim, ou zero na parede sem comprimento.
fn direcao(p: &Parede) -> [f64; 2] {
    let (x, y) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let l = x.hypot(y);
    if l > 0.0 { [x / l, y / l] } else { [0.0, 0.0] }
}

pub(super) fn invertidas(a: &Parede, b: &Parede) -> bool {
    let (u, v) = (direcao(a), direcao(b));
    u[0] * v[0] + u[1] * v[1] < COSSENO_DA_INVERTIDA
}

/// A mesma parede, do fim para o início.
pub(super) fn virar(p: &Parede) -> Parede {
    Parede {
        inicio: p.fim,
        fim: p.inicio,
        lado_referencia: match p.lado_referencia {
            LadoReferencia::Centro => LadoReferencia::Centro,
            LadoReferencia::Esquerdo => LadoReferencia::Direito,
            LadoReferencia::Direito => LadoReferencia::Esquerdo,
        },
        material_face_esquerda: p.material_face_direita,
        material_face_direita: p.material_face_esquerda,
        ..p.clone()
    }
}

fn perto(a: PontoPlanta, b: PontoPlanta) -> bool {
    proximo(a.x, b.x) && proximo(a.y, b.y)
}

/// A parede virada traz os números do projeto a menos do arredondamento: fica com os do projeto.
pub(super) fn assentar(nova: &mut Parede, atual: &Parede) {
    if perto(nova.inicio, atual.inicio)
        && perto(nova.fim, atual.fim)
        && proximo(nova.espessura, atual.espessura)
        && proximo(nova.altura, atual.altura)
        && nova.lado_referencia == atual.lado_referencia
    {
        nova.inicio = atual.inicio;
        nova.fim = atual.fim;
        nova.espessura = atual.espessura;
        nova.altura = atual.altura;
    }
}

/// Como [`assentar`], para a abertura da parede virada.
pub(super) fn assentar_abertura(nova: &mut Abertura, atual: &Abertura) {
    let medidas = |a: &Abertura| [a.posicao, a.largura, a.altura, a.peitoril];
    if nova.parede == atual.parede
        && medidas(nova)
            .iter()
            .zip(medidas(atual))
            .all(|(a, b)| proximo(*a, b))
    {
        nova.posicao = atual.posicao;
        nova.largura = atual.largura;
        nova.altura = atual.altura;
        nova.peitoril = atual.peitoril;
    }
}

/// Leva a abertura da parede `de` para a mesma parede virada, `para`.
pub(super) fn virar_abertura(a: &mut Abertura, de: &Parede, para: &Parede) {
    let comprimento = (de.fim.x - de.inicio.x).hypot(de.fim.y - de.inicio.y);
    a.posicao = (comprimento - a.posicao - a.largura).max(0.0);
    a.sentido = a.sentido.map(|s| converter_sentido(s, de, para));
}

/// Os quatro cantos do corpo da parede na planta, em ordem fixa: as pontas da face esquerda e as da direita.
fn cantos(p: &Parede) -> [PontoPlanta; 4] {
    let [ux, uy] = direcao(p);
    let (esquerda, direita) = match p.lado_referencia {
        LadoReferencia::Centro => (p.espessura / 2.0, -p.espessura / 2.0),
        LadoReferencia::Esquerdo => (0.0, -p.espessura),
        LadoReferencia::Direito => (p.espessura, 0.0),
    };
    let em = |q: PontoPlanta, n: f64| PontoPlanta::novo(q.x - uy * n, q.y + ux * n);
    [
        em(p.inicio, esquerda),
        em(p.fim, esquerda),
        em(p.inicio, direita),
        em(p.fim, direita),
    ]
}

/// A parede ocupa outro lugar, ou tem outra altura ou outro nível: mais de 0,1 mm. O que a pessoa dá a ela
/// (etiquetas, ambiente, fase) não conta, nem a linha de referência, se o corpo é o mesmo.
pub(super) fn mudou(nova: &Parede, atual: &Parede) -> bool {
    let mesmo_corpo = cantos(nova)
        .iter()
        .zip(cantos(atual))
        .all(|(a, b)| perto(*a, b));
    !(mesmo_corpo && proximo(nova.altura, atual.altura) && nova.nivel == atual.nivel)
}

/// Se o lado de referência é a face à esquerda de quem vai do início ao fim (no eixo do meio também).
fn referencia_a_esquerda(p: &Parede) -> bool {
    p.lado_referencia != LadoReferencia::Direito
}

/// O sentido `s`, dado na parede `de`, escrito na parede `para` sem mudar a porta na obra: a dobradiça segue na mesma
/// ponta do vão, e a folha abre para a mesma face.
pub(super) fn converter_sentido(s: SentidoAbertura, de: &Parede, para: &Parede) -> SentidoAbertura {
    // Virar a parede troca as pontas e as faces, e o lado de referência passa ou não junto.
    if (referencia_a_esquerda(de) == referencia_a_esquerda(para)) != invertidas(de, para) {
        return s;
    }
    SentidoAbertura {
        dobradica: match s.dobradica {
            LadoPorta::Esquerda => LadoPorta::Direita,
            LadoPorta::Direita => LadoPorta::Esquerda,
        },
        abre_para_referencia: !s.abre_para_referencia,
    }
}
