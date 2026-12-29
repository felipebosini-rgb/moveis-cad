//! O desenho livre de uma vista em coordenadas e estilos da vista (etapa 6A): a escala dela
//! leva o estilo de cota, os tipos de linha e a conversão de mm de papel para mm do modelo.
//!
//! A vista gerada ([`gerar_planta`](super::gerar_planta) e as outras) já nasce assim: texto,
//! setas e afastamento das cotas em mm **de papel** multiplicados pela escala (`DIMSCALE`), tipos
//! de linha em mm de papel levados ao modelo por `$LTSCALE`. O que o usuário desenha por cima
//! (o `Desenho2D` de dono `Vista`) tem de seguir a mesma convenção, senão a cota à mão sairia
//! com texto de 2,5 mm **do modelo** (invisível a 1:50) e não de 2,5 mm de papel. É o que
//! [`preparar_desenho_da_vista`] garante.

use modelo::{Documento2D, Forma2D};

use super::construtor::estilo_de_cota;
use super::{ESTILO_DE_COTA, ESTILO_DE_COTA_LIVRE, ParametrosVista};

/// Os mm de papel de uma medida (altura de texto, tamanho de seta, afastamento) em mm do modelo
/// de uma vista de escala `1:denominador`: 2,5 mm de papel a 1:50 são 125 mm do modelo.
pub fn papel_para_modelo(denominador: u32, mm_de_papel: f64) -> f64 {
    mm_de_papel * f64::from(denominador)
}

/// O documento já está na convenção da vista de escala `1:denominador` (nada a mudar em
/// [`preparar_desenho_da_vista`])?
pub fn desenho_da_vista_preparado(documento: &Documento2D, denominador: u32) -> bool {
    let escala = f64::from(denominador.max(1));
    documento.unidade == 4
        && (documento.escala_tipos_linha - escala).abs() <= 1e-9
        && documento
            .estilo_cota(ESTILO_DE_COTA)
            .is_some_and(|e| (e.numero(40, 1.0) - escala).abs() <= 1e-9)
}

/// Garante o estilo `AX-COTA-LIVRE` do desenho livre da planta. Se não existe, cria com a escala
/// padrão do programa (50). Se existe, não mexe, qualquer que seja a escala. Não toca em `AX-COTA`,
/// na unidade nem em `escala_tipos_linha`. Devolve se criou.
pub fn preparar_cota_livre(documento: &mut Documento2D) -> bool {
    let existe = documento
        .estilos_cota
        .iter()
        .any(|e| modelo::mesmo_nome(&e.nome, ESTILO_DE_COTA_LIVRE));
    if existe {
        return false;
    }
    let escala = ParametrosVista::default().escala_valida();
    documento
        .estilos_cota
        .push(estilo_de_cota(ESTILO_DE_COTA_LIVRE, escala));
    true
}

/// Põe o documento do desenho livre de uma vista na convenção da vista de escala
/// `1:denominador`. Devolve se mudou algo.
///
/// - Unidade em mm (`$INSUNITS` 4) e `$LTSCALE` igual ao denominador (tipos de linha em mm de
///   papel, como nas vistas geradas).
/// - Estilo de cota [`ESTILO_DE_COTA`] (`AX-COTA`): criado se não existe, com `DIMSCALE` igual ao
///   denominador e milímetros inteiros (o mesmo das cotas automáticas); se existe com outro
///   `DIMSCALE` (a vista mudou de escala), o valor é trocado e **as cotas desse estilo são
///   refeitas** (texto, setas e afastamento acompanham a escala nova). Os demais estilos não são
///   tocados.
///
/// Idempotente: chamar duas vezes seguidas não muda nada na segunda.
pub fn preparar_desenho_da_vista(documento: &mut Documento2D, denominador: u32) -> bool {
    let escala = f64::from(denominador.max(1));
    let mut mudou = false;
    if documento.unidade != 4 {
        documento.unidade = 4;
        mudou = true;
    }
    if (documento.escala_tipos_linha - escala).abs() > 1e-9 {
        documento.escala_tipos_linha = escala;
        mudou = true;
    }
    let posicao = documento
        .estilos_cota
        .iter()
        .position(|e| modelo::mesmo_nome(&e.nome, ESTILO_DE_COTA));
    let escala_do_estilo = match posicao {
        None => {
            documento
                .estilos_cota
                .push(estilo_de_cota(ESTILO_DE_COTA, escala));
            return true;
        }
        Some(i) => documento.estilos_cota[i].numero(40, 1.0),
    };
    if (escala_do_estilo - escala).abs() > 1e-9 {
        if let Some(i) = posicao {
            documento.estilos_cota[i].definir(40, format!("{escala}"));
        }
        let mut refazer = false;
        for e in &mut documento.modelo {
            if let Forma2D::Cota(c) = &mut e.forma
                && modelo::mesmo_nome(&c.estilo, ESTILO_DE_COTA)
            {
                c.desatualizada = true;
                refazer = true;
            }
        }
        if refazer {
            crate::cotas::atualizar_cotas(documento);
        }
        mudou = true;
    }
    mudou
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn papel_para_modelo_multiplica_pela_escala() {
        assert_eq!(papel_para_modelo(50, 2.5), 125.0);
        assert_eq!(papel_para_modelo(1, 2.5), 2.5);
    }

    #[test]
    fn preparar_e_idempotente_e_cria_o_estilo() {
        let mut d = Documento2D::novo();
        assert!(preparar_desenho_da_vista(&mut d, 25));
        let e = d
            .estilos_cota
            .iter()
            .find(|e| e.nome == ESTILO_DE_COTA)
            .unwrap();
        assert_eq!(e.numero(40, 1.0), 25.0);
        assert_eq!(d.escala_tipos_linha, 25.0);
        let antes = d.clone();
        assert!(!preparar_desenho_da_vista(&mut d, 25));
        assert_eq!(d, antes);
        // Outra escala troca só o DIMSCALE.
        assert!(preparar_desenho_da_vista(&mut d, 100));
        assert_eq!(
            d.estilos_cota
                .iter()
                .filter(|e| e.nome == ESTILO_DE_COTA)
                .count(),
            1
        );
        assert_eq!(
            d.estilo_cota(ESTILO_DE_COTA).unwrap().numero(40, 1.0),
            100.0
        );
    }
}
