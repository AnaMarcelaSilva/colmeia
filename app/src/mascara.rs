//! Máscaras dos campos com formato: a pessoa digita e o campo já fica no jeito
//! certo (data com barras, hora com dois-pontos, porta só com números, nome de
//! branch e de projeto em minúsculas, sem acento e com hífen).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mascara {
    /// dd/mm/aaaa
    Data,
    /// hh:mm
    Hora,
    /// Só algarismos, até tantos.
    Numero(usize),
    /// Nome de branch: minúsculas, sem acento, espaço vira hífen; aceita `/`, `.` e `_`.
    Branch,
    /// Nome de projeto ou pasta: minúsculas, sem acento, espaço vira hífen; aceita `.` e `_`.
    Nome,
}

pub fn aplicar(m: Mascara, texto: &str) -> String {
    match m {
        Mascara::Data => com_separador(texto, 8, &[(2, '/'), (4, '/')]),
        Mascara::Hora => com_separador(texto, 4, &[(2, ':')]),
        Mascara::Numero(max) => texto.chars().filter(char::is_ascii_digit).take(max).collect(),
        Mascara::Branch => nome(texto, "/._"),
        Mascara::Nome => nome(texto, "._"),
    }
}

/// Guarda até `max` algarismos e põe cada separador depois da posição dada,
/// só quando já existe algarismo depois dele (apagar não deixa barra sobrando).
fn com_separador(texto: &str, max: usize, seps: &[(usize, char)]) -> String {
    let digitos: Vec<char> = texto.chars().filter(char::is_ascii_digit).take(max).collect();
    let mut saida = String::new();
    for (i, c) in digitos.iter().enumerate() {
        if let Some((_, s)) = seps.iter().find(|(pos, _)| *pos == i) {
            saida.push(*s);
        }
        saida.push(*c);
    }
    saida
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }
}

/// Enquanto a pessoa digita: o hífen do fim fica (ela pode estar no meio de
/// "nova tela"), mas nunca dois seguidos nem no começo.
fn nome(texto: &str, extras: &str) -> String {
    let mut saida = String::new();
    for c in texto.chars().flat_map(char::to_lowercase).map(sem_acento) {
        if c.is_ascii_alphanumeric() || extras.contains(c) {
            saida.push(c);
        } else if (c == '-' || c.is_whitespace()) && !saida.is_empty() && !saida.ends_with('-') {
            saida.push('-');
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn data_ganha_barras_e_so_aceita_numeros() {
        assert_eq!(aplicar(Mascara::Data, "03122026"), "03/12/2026");
        assert_eq!(aplicar(Mascara::Data, "0312"), "03/12");
        assert_eq!(aplicar(Mascara::Data, "03/1"), "03/1");
        assert_eq!(aplicar(Mascara::Data, "03/"), "03");
        assert_eq!(aplicar(Mascara::Data, "ab03/12/20261"), "03/12/2026");
    }

    #[test]
    fn hora_e_numero() {
        assert_eq!(aplicar(Mascara::Hora, "1730"), "17:30");
        assert_eq!(aplicar(Mascara::Hora, "17:"), "17");
        assert_eq!(aplicar(Mascara::Numero(5), "54a32x99"), "54329");
    }

    #[test]
    fn branch_e_nome_ficam_minusculos_sem_acento() {
        assert_eq!(aplicar(Mascara::Branch, "Fix/Cupom de Promoção"), "fix/cupom-de-promocao");
        assert_eq!(aplicar(Mascara::Branch, "nova "), "nova-");
        assert_eq!(aplicar(Mascara::Branch, " -a  b"), "a-b");
        assert_eq!(aplicar(Mascara::Nome, "Loja Web/2"), "loja-web2");
        assert_eq!(aplicar(Mascara::Nome, "api_pedidos.v2"), "api_pedidos.v2");
    }
}
