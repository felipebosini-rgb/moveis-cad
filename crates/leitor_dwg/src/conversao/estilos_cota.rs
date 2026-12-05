//! Estilos de cota (DIMSTYLE).
//!
//! Cada estilo do DWG vira um [`EstiloCota`] com as variáveis guardadas pelo CÓDIGO DE GRUPO do
//! DXF, na mesma ordem e com o mesmo conjunto que o leitor de DXF do `cad2d` tira do que o
//! gravador de DXF da `acadrust` escreve (`write_dimstyle_entry`): só entram os códigos que
//! [`codigo_de_estilo_cota`] aceita, e o que o gravador omite por versão (blocos de seta,
//! DIMATFIT e pesos de linha só do R2000 em diante, DIMATFIT só depois do R14) também fica de
//! fora aqui. Os blocos de seta (341 a 344) entram pelo nome do bloco e o DIMTXSTY (340) vira o
//! `estilo_texto`, pelo nome. Nenhum campo aceito é ângulo, então não há conversão de graus.

use acadrust::tables::DimStyle;
use acadrust::types::{DxfVersion, Handle};
use cad2d::documento::codigo_de_estilo_cota;
use cad2d::dxf::numero_dxf;
use modelo::{EstiloCota, mesmo_nome};

use super::Ctx;

/// Onde as variáveis de um estilo são montadas: o estilo, o aviso e o contexto.
struct Montagem {
    estilo: EstiloCota,
    /// Avisos do estilo, em ordem (o `Ctx` os deduplica).
    avisos: Vec<String>,
}

impl Montagem {
    /// Real finito, no formato do DXF; não finito é descartado, com aviso.
    fn real(&mut self, codigo: i32, valor: f64) {
        match numero_dxf(valor) {
            Ok(texto) => self.estilo.definir(codigo, texto),
            Err(_) => self.avisos.push(format!(
                "Estilo de cota {}: número não finito no grupo {codigo}; variável ignorada.",
                self.estilo.nome
            )),
        }
    }

    fn inteiro(&mut self, codigo: i32, valor: i16) {
        self.estilo.definir(codigo, valor.to_string());
    }

    fn logico(&mut self, codigo: i32, valor: bool) {
        self.estilo.definir(codigo, if valor { "1" } else { "0" });
    }

    /// DIMPOST e DIMAPOST: o valor não pode ter quebra de linha (o gravador de DXF recusa).
    fn texto(&mut self, codigo: i32, valor: &str) {
        if valor.contains(['\r', '\n']) {
            self.avisos.push(format!(
                "Estilo de cota {}: o texto do grupo {codigo} tem quebra de linha; variável \
                 ignorada.",
                self.estilo.nome
            ));
        } else {
            self.estilo.definir(codigo, valor);
        }
    }
}

impl Ctx<'_> {
    /// Converte os DIMSTYLE. O estilo do DWG substitui inteiro o de mesmo nome do documento novo
    /// (o `Standard` do programa), sem as variáveis padrão do programa.
    pub(super) fn estilos_de_cota(&mut self) {
        let doc = self.doc;
        for ds in doc.dim_styles.iter() {
            if ds.name.is_empty() || ds.xref_dependent {
                continue;
            }
            let estilo = self.estilo_de_cota(ds);
            match self
                .saida
                .estilos_cota
                .iter_mut()
                .find(|e| mesmo_nome(&e.nome, &ds.name))
            {
                Some(existente) => {
                    // Como o leitor de DXF: o nome que já estava no documento é mantido.
                    let nome = std::mem::take(&mut existente.nome);
                    *existente = estilo;
                    existente.nome = nome;
                }
                None => self.saida.estilos_cota.push(estilo),
            }
        }
    }

    fn estilo_de_cota(&mut self, ds: &DimStyle) -> EstiloCota {
        let v = self.doc.version;
        let r2000 = v >= DxfVersion::AC1015;
        let mut m = Montagem {
            estilo: EstiloCota::novo(&ds.name),
            avisos: Vec::new(),
        };

        // Na ordem em que o gravador de DXF escreve (só os códigos aceitos).
        if !ds.dimpost.is_empty() && ds.dimpost != "<>" {
            m.texto(3, &ds.dimpost);
        }
        if !ds.dimapost.is_empty() {
            m.texto(4, &ds.dimapost);
        }
        for (codigo, valor) in [
            (40, ds.dimscale),
            (41, ds.dimasz),
            (42, ds.dimexo),
            (43, ds.dimdli),
            (44, ds.dimexe),
            (45, ds.dimrnd),
            (46, ds.dimdle),
            (47, ds.dimtp),
            (48, ds.dimtm),
            (140, ds.dimtxt),
            (141, ds.dimcen),
            (142, ds.dimtsz),
            (143, ds.dimaltf),
            (144, ds.dimlfac),
            (145, ds.dimtvp),
            (146, ds.dimtfac),
            (147, ds.dimgap),
        ] {
            m.real(codigo, valor);
        }
        if ds.dimaltrnd != 0.0 {
            m.real(148, ds.dimaltrnd);
        }
        m.logico(71, ds.dimtol);
        m.logico(72, ds.dimlim);
        m.logico(73, ds.dimtih);
        m.logico(74, ds.dimtoh);
        m.logico(75, ds.dimse1);
        m.logico(76, ds.dimse2);
        m.inteiro(77, ds.dimtad);
        m.inteiro(78, ds.dimzin);
        m.inteiro(79, ds.dimazin);
        m.logico(170, ds.dimalt);
        m.inteiro(171, ds.dimaltd);
        m.logico(172, ds.dimtofl);
        m.logico(173, ds.dimsah);
        m.logico(174, ds.dimtix);
        m.logico(175, ds.dimsoxd);
        m.inteiro(176, ds.dimclrd);
        m.inteiro(177, ds.dimclre);
        m.inteiro(178, ds.dimclrt);
        m.inteiro(179, ds.dimadec);
        m.inteiro(271, ds.dimdec);
        m.inteiro(272, ds.dimtdec);
        m.inteiro(273, ds.dimaltu);
        m.inteiro(274, ds.dimalttd);
        m.inteiro(275, ds.dimaunit);
        m.inteiro(276, ds.dimfrac);
        m.inteiro(277, ds.dimlunit);
        m.inteiro(278, ds.dimdsep);
        m.inteiro(279, ds.dimtmove);
        m.inteiro(280, ds.dimjust);
        m.logico(281, ds.dimsd1);
        m.logico(282, ds.dimsd2);
        m.inteiro(283, ds.dimtolj);
        m.inteiro(284, ds.dimtzin);
        m.inteiro(285, ds.dimaltz);
        m.inteiro(286, ds.dimalttz);
        m.logico(288, ds.dimupt);
        if v > DxfVersion::AC1014 {
            m.inteiro(289, ds.dimatfit);
        }

        // Estilo de texto (340) e blocos de seta (341 a 344), pelo nome.
        if !ds.dimtxsty_handle.is_null() {
            match self.nome_do_estilo_de_texto_da_cota(ds.dimtxsty_handle) {
                Some(nome) => m.estilo.estilo_texto = nome,
                None => m.avisos.push(format!(
                    "Estilo de cota {}: estilo de texto não encontrado; usado Standard.",
                    ds.name
                )),
            }
        }
        if r2000 {
            for (codigo, handle) in [
                (341, ds.dimldrblk),
                (342, ds.dimblk),
                (343, ds.dimblk1),
                (344, ds.dimblk2),
            ] {
                if handle.is_null() {
                    continue;
                }
                match self.nome_do_bloco_de_seta(handle) {
                    Some(nome) if !nome.contains(['\r', '\n']) => m.estilo.definir(codigo, nome),
                    _ => m.avisos.push(format!(
                        "Estilo de cota {}: bloco de seta não encontrado; usada a seta cheia.",
                        ds.name
                    )),
                }
            }
            m.inteiro(371, ds.dimlwd);
            m.inteiro(372, ds.dimlwe);
        }

        debug_assert!(
            m.estilo
                .variaveis
                .iter()
                .all(|x| codigo_de_estilo_cota(x.codigo) || (341..=344).contains(&x.codigo))
        );
        for aviso in m.avisos {
            self.avisar(aviso);
        }
        m.estilo
    }

    /// Nome do estilo de texto com esse handle.
    fn nome_do_estilo_de_texto_da_cota(&self, handle: Handle) -> Option<String> {
        self.doc
            .text_styles
            .iter()
            .find(|t| t.handle == handle && !t.name.is_empty())
            .map(|t| t.name.clone())
    }

    /// Nome do bloco com esse handle (o registro da tabela de blocos).
    fn nome_do_bloco_de_seta(&self, handle: Handle) -> Option<String> {
        self.doc
            .block_records
            .iter()
            .find(|b| b.handle == handle && !b.name.is_empty())
            .map(|b| b.name.clone())
    }
}
