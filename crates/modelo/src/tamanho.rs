//! Estimativa do tamanho **em memória** de um valor, sem dependência nova: um `Serializer` do
//! `serde` que não escreve nada e só soma bytes.
//!
//! Serve ao limite em bytes do [`Historico`](crate::Historico): cada [`Registro`](crate::Registro)
//! pergunta quanto pesa uma vez, ao entrar na pilha. A conta anda pelo valor como o `serde` o vê
//! (o mesmo caminho do JSON do diário) e soma o que cada parte ocupa na memória:
//!
//! - número, `bool` e `char`: o `size_of` do tipo (`f64` = 8, `i32` = 4, `bool` = 1);
//! - texto: 24 (o `String`) mais o comprimento; lista, mapa e `Option`: 24 (o `Vec`) ou 8 mais os
//!   elementos; cada campo de struct e cada variante de enum: o que ele pesa, mais 8 de
//!   indireção por variante (cobre o `Box` e o rótulo do enum);
//! - o `Id` (UUID) conta 16, porque este serializador diz que **não** é legível por humanos (o
//!   `uuid` então entrega os 16 bytes, e não o texto de 36).
//!
//! É uma **estimativa**: não vê o preenchimento (padding) das structs, a capacidade a mais dos
//! `Vec` nem o que o alocador gasta por bloco; campos que o `serde` pula quando vazios
//! (`skip_serializing_if`) não contam. Para os registros do modelo, ela fica na ordem de grandeza
//! do que o alocador conta (medida em `cad2d/tests/historico_capacidade.rs`, ver o rastreio). O
//! que importa ao limite é que ela **cresce com o conteúdo** e custa uma passada só.

use std::fmt::Display;

use crate::desenho2d::{Forma2D, Linha};
use serde::ser::{
    Error as ErroSer, Serialize, SerializeMap, SerializeSeq, SerializeStruct,
    SerializeStructVariant, SerializeTuple, SerializeTupleStruct, SerializeTupleVariant,
    Serializer,
};

/// Peso de um `Vec`, `String` ou lista como o `serde` os vê (ponteiro, capacidade, tamanho).
const CABECALHO: usize = 24;
/// Peso da indireção de uma variante de enum ou de um `Option` presente.
const INDIRECAO: usize = 8;

/// Nome do campo que o `serde` escreve como rótulo da [`Forma2D`] de uma entidade (`#[serde(tag =
/// "forma")]`): vê-lo é saber que uma [`Entidade2D`] está passando.
const ROTULO_DA_FORMA: &str = "forma";

/// A **folga** de uma entidade 2D na memória. O `serde` conta os campos da forma que a entidade
/// tem (uma linha são 48 bytes), mas a entidade ocupa na memória o tamanho da **maior** variante
/// de [`Forma2D`] (a cota e a janela são grandes): uma `Entidade2D` tem 760 bytes, qualquer que
/// seja a forma. Sem esta folga, a estimativa de um passo que copia 100 mil linhas ficava em
/// 0,3 do que o alocador conta (ver o rastreio, "Etapa 5A"). A folga é a diferença entre a maior
/// variante e a linha (a forma comum): a entidade de forma maior (cota) é superestimada por
/// pouco, a estimativa não faz falta nesses casos (são raras).
const FOLGA_DA_ENTIDADE: usize = std::mem::size_of::<Forma2D>() - std::mem::size_of::<Linha>();

/// Erro que nunca acontece (o contador não falha); existe só porque o `Serializer` pede um tipo
/// de erro.
#[derive(Debug)]
pub(crate) struct Nunca;

impl Display for Nunca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("erro impossível do contador de bytes")
    }
}

impl std::error::Error for Nunca {}

impl ErroSer for Nunca {
    fn custom<T: Display>(_: T) -> Self {
        Nunca
    }
}

/// O contador: soma em `bytes` tudo o que passa por ele.
struct Contador<'a> {
    bytes: &'a mut usize,
    /// Só quando o contador lê uma **chave de mapa**: marca se o texto lido é o rótulo da forma.
    rotulo: Option<&'a mut bool>,
}

impl Contador<'_> {
    fn somar(&mut self, n: usize) {
        *self.bytes = self.bytes.saturating_add(n);
    }

    fn filho(&mut self) -> Contador<'_> {
        Contador {
            bytes: self.bytes,
            rotulo: None,
        }
    }
}

/// Estimativa, em bytes de memória, do valor (ver o módulo).
pub(crate) fn bytes_estimados<T: Serialize + ?Sized>(valor: &T) -> usize {
    let mut bytes = std::mem::size_of_val(valor);
    // O contador nunca falha; se um dia falhar, vale o que já foi somado.
    let _ = valor.serialize(Contador {
        bytes: &mut bytes,
        rotulo: None,
    });
    bytes
}

impl<'a> Serializer for Contador<'a> {
    type Ok = ();
    type Error = Nunca;
    type SerializeSeq = Contador<'a>;
    type SerializeTuple = Contador<'a>;
    type SerializeTupleStruct = Contador<'a>;
    type SerializeTupleVariant = Contador<'a>;
    type SerializeMap = Contador<'a>;
    type SerializeStruct = Contador<'a>;
    type SerializeStructVariant = Contador<'a>;

    fn serialize_bool(mut self, _: bool) -> Result<(), Nunca> {
        self.somar(1);
        Ok(())
    }
    fn serialize_i8(mut self, _: i8) -> Result<(), Nunca> {
        self.somar(1);
        Ok(())
    }
    fn serialize_i16(mut self, _: i16) -> Result<(), Nunca> {
        self.somar(2);
        Ok(())
    }
    fn serialize_i32(mut self, _: i32) -> Result<(), Nunca> {
        self.somar(4);
        Ok(())
    }
    fn serialize_i64(mut self, _: i64) -> Result<(), Nunca> {
        self.somar(8);
        Ok(())
    }
    fn serialize_i128(mut self, _: i128) -> Result<(), Nunca> {
        self.somar(16);
        Ok(())
    }
    fn serialize_u8(mut self, _: u8) -> Result<(), Nunca> {
        self.somar(1);
        Ok(())
    }
    fn serialize_u16(mut self, _: u16) -> Result<(), Nunca> {
        self.somar(2);
        Ok(())
    }
    fn serialize_u32(mut self, _: u32) -> Result<(), Nunca> {
        self.somar(4);
        Ok(())
    }
    fn serialize_u64(mut self, _: u64) -> Result<(), Nunca> {
        self.somar(8);
        Ok(())
    }
    fn serialize_u128(mut self, _: u128) -> Result<(), Nunca> {
        self.somar(16);
        Ok(())
    }
    fn serialize_f32(mut self, _: f32) -> Result<(), Nunca> {
        self.somar(4);
        Ok(())
    }
    fn serialize_f64(mut self, _: f64) -> Result<(), Nunca> {
        self.somar(8);
        Ok(())
    }
    fn serialize_char(mut self, _: char) -> Result<(), Nunca> {
        self.somar(4);
        Ok(())
    }
    fn serialize_str(mut self, s: &str) -> Result<(), Nunca> {
        if let Some(r) = self.rotulo.as_deref_mut() {
            *r = s == ROTULO_DA_FORMA;
        }
        self.somar(CABECALHO + s.len());
        Ok(())
    }
    fn serialize_bytes(mut self, b: &[u8]) -> Result<(), Nunca> {
        self.somar(CABECALHO + b.len());
        Ok(())
    }
    fn serialize_none(mut self) -> Result<(), Nunca> {
        self.somar(1);
        Ok(())
    }
    fn serialize_some<T: Serialize + ?Sized>(mut self, v: &T) -> Result<(), Nunca> {
        self.somar(INDIRECAO);
        v.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Nunca> {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Nunca> {
        Ok(())
    }
    fn serialize_unit_variant(
        mut self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), Nunca> {
        self.somar(1);
        Ok(())
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        v: &T,
    ) -> Result<(), Nunca> {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        mut self,
        _: &'static str,
        _: u32,
        _: &'static str,
        v: &T,
    ) -> Result<(), Nunca> {
        self.somar(INDIRECAO);
        v.serialize(self)
    }
    fn serialize_seq(mut self, _: Option<usize>) -> Result<Contador<'a>, Nunca> {
        self.somar(CABECALHO);
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Contador<'a>, Nunca> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Contador<'a>, Nunca> {
        Ok(self)
    }
    fn serialize_tuple_variant(
        mut self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Contador<'a>, Nunca> {
        self.somar(INDIRECAO);
        Ok(self)
    }
    fn serialize_map(mut self, _: Option<usize>) -> Result<Contador<'a>, Nunca> {
        self.somar(CABECALHO);
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Contador<'a>, Nunca> {
        Ok(self)
    }
    fn serialize_struct_variant(
        mut self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Contador<'a>, Nunca> {
        self.somar(INDIRECAO);
        Ok(self)
    }

    /// Faz o `uuid` entregar os 16 bytes, e não o texto de 36 caracteres.
    fn is_human_readable(&self) -> bool {
        false
    }
}

impl SerializeSeq for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

impl SerializeTuple for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

impl SerializeTupleStruct for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

impl SerializeTupleVariant for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

impl SerializeMap for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, k: &T) -> Result<(), Nunca> {
        // A entidade 2D (`#[serde(flatten)]` na forma) passa como mapa; a chave `forma` é o rótulo
        // da forma, e marca onde somar a folga da entidade.
        let (mut lixo, mut e_rotulo) = (0usize, false);
        let _ = k.serialize(Contador {
            bytes: &mut lixo,
            rotulo: Some(&mut e_rotulo),
        });
        if e_rotulo {
            self.somar(FOLGA_DA_ENTIDADE);
        }
        k.serialize(self.filho())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

impl SerializeStruct for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _: &'static str,
        v: &T,
    ) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

impl SerializeStructVariant for Contador<'_> {
    type Ok = ();
    type Error = Nunca;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _: &'static str,
        v: &T,
    ) -> Result<(), Nunca> {
        v.serialize(self.filho())
    }
    fn end(self) -> Result<(), Nunca> {
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(serde::Serialize)]
    struct Exemplo {
        a: f64,
        b: String,
        c: Vec<i32>,
        d: Option<bool>,
    }

    #[test]
    fn soma_o_que_cada_parte_pesa() {
        let e = Exemplo {
            a: 1.0,
            b: "abc".into(),
            c: vec![1, 2, 3],
            d: Some(true),
        };
        // size_of_val(Exemplo) + f64 8 + (24 + 3) + (24 + 3*4) + (8 + 1)
        let esperado = std::mem::size_of::<Exemplo>() + 8 + 27 + 36 + 9;
        assert_eq!(bytes_estimados(&e), esperado);
    }

    #[test]
    fn a_entidade_conta_o_tamanho_da_maior_forma() {
        use crate::desenho2d::{Entidade2D, Forma2D};
        let e = Entidade2D::nova(Forma2D::Linha(Linha::default()));
        // Dentro de uma lista (como nos registros): 24 do `Vec` mais 24 do cabeçalho da lista.
        let estimado = bytes_estimados(&vec![e]) - 2 * CABECALHO;
        let real = std::mem::size_of::<Entidade2D>();
        // Perto da memória de verdade (o `Id` conta 16, as strings vazias 24, os números 8).
        assert!(
            estimado >= real && estimado * 2 <= real * 3,
            "estimado {estimado}, real {real}"
        );
    }

    #[test]
    fn cresce_com_o_conteudo() {
        let pequeno = Exemplo {
            a: 0.0,
            b: String::new(),
            c: vec![],
            d: None,
        };
        let grande = Exemplo {
            a: 0.0,
            b: "x".repeat(1000),
            c: vec![0; 1000],
            d: None,
        };
        assert!(bytes_estimados(&grande) > bytes_estimados(&pequeno) + 4500);
    }
}
