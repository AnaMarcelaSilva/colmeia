//! Clicar no texto que está sendo digitado no Claude Code leva o cursor até
//! ali. O terminal não tem um comando para isso: em tela cheia o Claude Code
//! pede o mouse e o clique vai para ele; no modo comum, o clique vira as
//! setas que levariam o cursor da célula de agora até a clicada.

use std::ops::RangeInclusive;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Term, TermMode};

/// As duas primeiras colunas da caixa são o sinal (❯ ou !) e um espaço.
pub const RECUO: usize = 2;
/// Até onde procurar as réguas da caixa, a partir do cursor.
const MAX_LINHAS: i32 = 500;

/// As linhas do texto na caixa do Claude Code, entre as duas réguas.
pub struct Caixa {
    primeira: i32,
    ultima: i32,
    /// O sinal da primeira linha; `None` quando ela rolou para fora da caixa.
    sinal: Option<char>,
    /// Quantas linhas as réguas dizem que rolaram para fora ("↑ 34 more").
    pub escondidas: usize,
}

impl Caixa {
    /// As linhas do texto que estão na tela.
    pub fn linhas(&self) -> RangeInclusive<i32> {
        self.primeira.max(0)..=self.ultima
    }
}

/// O que mandar ao programa para o cursor ir até `alvo`, ou `None` quando o
/// clique não foi no texto da caixa: fora dela, clicar segue sem efeito, para
/// um clique que só queria o foco não responder uma pergunta do agente.
pub fn mover_cursor<T>(term: &Term<T>, alvo: Point) -> Option<Vec<u8>> {
    let cursor = term.grid().cursor.point;
    let caixa = achar_caixa(term, cursor.line.0)?;
    if !caixa.linhas().contains(&alvo.line.0) {
        return None;
    }
    let modo = *term.mode();
    if modo.intersects(TermMode::MOUSE_MODE) {
        return Some(clique((alvo.column.0 + 1, alvo.line.0 as usize + 1), modo.contains(TermMode::SGR_MOUSE)));
    }
    caixa.sinal?;
    let bytes = sequencia_das_setas(term, &setas_ate(term, &caixa, cursor, parada_em(term, alvo)));
    (!bytes.is_empty()).then_some(bytes)
}

/// As setas (a letra e quantas vezes) como o programa as espera.
pub fn sequencia_das_setas<T>(term: &Term<T>, setas: &[(u8, usize)]) -> Vec<u8> {
    let prefixo: &[u8] = if term.mode().contains(TermMode::APP_CURSOR) { b"\x1bO" } else { b"\x1b[" };
    setas.iter().flat_map(|(letra, vezes)| [prefixo, &[*letra]].concat().repeat(*vezes)).collect()
}

pub fn achar_caixa<T>(term: &Term<T>, cursor: i32) -> Option<Caixa> {
    let grid = term.grid();
    if grid.columns() <= RECUO {
        return None;
    }
    let inicio = |l: i32| (grid[Line(l)][Column(0)].c, grid[Line(l)][Column(1)].c);
    let regua = |l: i32| inicio(l) == ('─', '─');
    let recuada = |l: i32| inicio(l).0 == ' ' && inicio(l).1.is_whitespace();

    let topo = grid.topmost_line().0.max(cursor - MAX_LINHAS);
    let mut primeira = cursor;
    while recuada(primeira) && primeira > topo && !regua(primeira - 1) {
        primeira -= 1;
    }
    if primeira <= topo || !regua(primeira - 1) {
        return None;
    }
    let sinal = match inicio(primeira) {
        (c @ ('❯' | '>' | '!'), e) if e.is_whitespace() => Some(c),
        _ if recuada(primeira) => None,
        _ => return None,
    };
    let fundo = grid.bottommost_line().0;
    let mut ultima = cursor;
    while ultima < fundo && !regua(ultima + 1) {
        ultima += 1;
        if !recuada(ultima) {
            return None;
        }
    }
    let escondidas = [primeira - 1, ultima + 1].into_iter().filter(|l| *l <= fundo).map(|l| linhas_fora(term, l)).sum();
    (ultima < fundo).then_some(Caixa { primeira, ultima, sinal, escondidas })
}

/// O número de "─── ↑ 34 more ───", ou 0 numa régua comum.
fn linhas_fora<T>(term: &Term<T>, regua: i32) -> usize {
    let texto: String = term.grid()[Line(regua)].into_iter().map(|c| c.c).collect();
    let palavras: Vec<&str> = texto.split_whitespace().collect();
    palavras.windows(3).find(|p| matches!(p[0], "↑" | "↓") && p[2] == "more").and_then(|p| p[1].parse().ok()).unwrap_or(0)
}

/// As setas do cursor até o alvo: a letra da sequência e quantas vezes.
pub fn setas_ate<T>(term: &Term<T>, caixa: &Caixa, cursor: Point, alvo: Point) -> Vec<(u8, usize)> {
    let (de, ate) = (cursor.line.0, alvo.line.0);
    if de == ate || lista_aberta(term, caixa, cursor) {
        // Com a lista de arquivos ou de comandos aberta, ↑ e ↓ andam nela: o
        // caminho é todo de lado.
        let passos = passos_de_lado(term, cursor, alvo);
        return vec![(if passos < 0 { b'D' } else { b'C' }, passos.unsigned_abs())];
    }
    let (antes, ate_o_alvo) = (indice(term, cursor), indice(term, alvo));
    // Primeiro o começo da linha: dali, ↑ e ↓ caem sempre no começo da outra,
    // sem depender do tamanho dela nem das letras largas. Nunca uma ← a mais:
    // no começo do texto ela abre os agentes do Claude Code.
    let vertical = if ate < de { b'A' } else { b'B' };
    vec![(b'D', antes), (vertical, de.abs_diff(ate) as usize), (b'C', ate_o_alvo)]
}

/// Quantas paradas há na linha antes da que fica no ponto (ou logo antes dele).
fn indice<T>(term: &Term<T>, ponto: Point) -> usize {
    let p = paradas(term, ponto.line.0);
    // Depois do fim que a grade mostra só há espaços, um por coluna.
    let depois = p.last().map_or(0, |fim| ponto.column.0.saturating_sub(*fim));
    p.iter().filter(|c| **c <= ponto.column.0).count().saturating_sub(1) + depois
}

/// A última parada até a célula; antes do texto, a primeira.
pub fn parada_em<T>(term: &Term<T>, ponto: Point) -> Point {
    let p = paradas(term, ponto.line.0);
    let coluna = p.iter().rev().find(|c| **c <= ponto.column.0).unwrap_or(&p[0]);
    Point::new(ponto.line, Column(*coluna))
}

/// Quantas → (ou ←, se negativo) levam de um ponto ao outro. Passar de uma
/// linha para a outra vale um passo (o espaço ou a quebra), menos na palavra
/// cortada na borda. Entre linhas é uma estimativa: a tela não mostra os
/// espaços no fim delas.
pub fn passos_de_lado<T>(term: &Term<T>, de: Point, ate: Point) -> isize {
    let cheia = term.grid().columns() - RECUO;
    let (a, b) = (de.line.0.min(ate.line.0), de.line.0.max(ate.line.0));
    let entre: usize = (a..b)
        .map(|l| {
            let p = paradas(term, l);
            p.len() - usize::from(p.last().is_some_and(|fim| *fim >= cheia))
        })
        .sum();
    let entre = if ate.line < de.line { -(entre as isize) } else { entre as isize };
    entre + indice(term, ate) as isize - indice(term, de) as isize
}

/// As colunas em que o cursor para numa linha, com o fim do texto por último.
/// Os espaços no fim dela não aparecem na grade, mas o cursor pode estar
/// depois deles: a linha vai pelo menos até ele.
pub fn paradas<T>(term: &Term<T>, linha: i32) -> Vec<usize> {
    let grid = term.grid();
    let celulas = &grid[Line(linha)];
    let cursor = grid.cursor.point;
    let minimo = if cursor.line.0 == linha { cursor.column.0 } else { 0 };
    // O esmaecido é sugestão do Claude Code, não texto digitado.
    let escrita = |c: &usize| {
        let celula = &celulas[Column(*c)];
        !celula.flags.contains(Flags::DIM) && (!celula.c.is_whitespace() || celula.flags.contains(Flags::WIDE_CHAR_SPACER))
    };
    let fim = (RECUO..grid.columns()).rev().find(escrita).map_or(RECUO, |c| c + 1).max(minimo);
    let letras: Vec<(usize, char)> = (RECUO..fim).filter(|c| !metade(&celulas[Column(*c)])).map(|c| (c, celulas[Column(c)].c)).collect();
    let mut saida = Vec::with_capacity(letras.len() + 1);
    let mut i = 0;
    while i < letras.len() {
        saida.push(letras[i].0);
        i += etiqueta(&letras[i..]).unwrap_or(1);
    }
    saida.push(fim);
    saida
}

/// A célula é só a sobra de uma letra larga.
pub fn metade(celula: &Cell) -> bool {
    celula.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
}

/// Quantas letras tem a etiqueta que começa aqui, se houver uma: o Claude Code
/// mostra a colagem grande e a imagem como "[Pasted text #1 +30 lines]" e
/// "[Image #1]", e o cursor passa por elas num passo só.
fn etiqueta(letras: &[(usize, char)]) -> Option<usize> {
    if letras[0].1 != '[' {
        return None;
    }
    let tamanho = letras.iter().position(|(_, c)| *c == ']')? + 1;
    let texto: String = letras[..tamanho].iter().map(|(_, c)| c).collect();
    (texto.starts_with("[Pasted text #") || texto.starts_with("[Image #")).then_some(tamanho)
}

/// A lista de sugestões do Claude Code pode estar aberta: o cursor está numa
/// menção de arquivo (@), num comando (/) ou no modo shell (!), ou a lista
/// aparece encostada na caixa. Ela continua aberta um pouco depois de o cursor
/// sair da menção.
fn lista_aberta<T>(term: &Term<T>, caixa: &Caixa, cursor: Point) -> bool {
    let grid = term.grid();
    let ate_o_cursor: String = (RECUO..cursor.column.0.min(grid.columns())).map(|c| grid[cursor.line][Column(c)].c).collect();
    let palavra = ate_o_cursor.rsplit(char::is_whitespace).next().unwrap_or_default();
    // Em tela cheia ela fica acima da caixa; no modo comum, embaixo.
    let sugestao = |l: i32| {
        if l < grid.topmost_line().0 || l > grid.bottommost_line().0 {
            return false;
        }
        let texto: String = grid[Line(l)].into_iter().map(|c| c.c).collect();
        let item = texto.trim_start_matches(|c: char| c.is_whitespace() || c == '❯');
        texto.starts_with("  ") && item.starts_with(['+', '*', '/', '@'])
    };
    caixa.sinal == Some('!')
        || palavra.starts_with(['@', '/'])
        || grid[Line(caixa.primeira)][Column(RECUO)].c == '/'
        || sugestao(caixa.primeira - 2)
        || sugestao(caixa.ultima + 2)
}

/// Apertar e soltar o botão esquerdo na célula (contada a partir de 1).
fn clique((coluna, linha): (usize, usize), sgr: bool) -> Vec<u8> {
    if sgr {
        return format!("\x1b[<0;{coluna};{linha}M\x1b[<0;{coluna};{linha}m").into_bytes();
    }
    // O formato antigo soma 32, não passa da coluna 223 e solta com o botão 3.
    let (x, y) = ((32 + coluna.min(223)) as u8, (32 + linha.min(223)) as u8);
    vec![0x1b, b'[', b'M', 32, x, y, 0x1b, b'[', b'M', 35, x, y]
}

#[cfg(test)]
pub mod testes {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::vte::ansi::Processor;

    const REGUA: &str = "────────────────────────────────────────";

    /// Uma tela de 40 colunas com a caixa e o cursor em (linha, coluna), de 0.
    pub fn tela(antes: &str, caixa: &[&str], (linha, coluna): (usize, usize)) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(40, 12), VoidListener);
        let texto = format!("{antes}resposta do agente\r\n{REGUA}\r\n{}\r\n{REGUA}\r\n  auto mode on\x1b[{};{}H", caixa.join("\r\n"), linha + 1, coluna + 1);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut term, texto.as_bytes());
        term
    }

    pub fn em(linha: i32, coluna: usize) -> Point {
        Point::new(Line(linha), Column(coluna))
    }

    /// As setas em letras: "3D 1A 5C".
    fn setas(term: &Term<VoidListener>, alvo: Point) -> String {
        let Some(bytes) = mover_cursor(term, alvo) else { return "nada".into() };
        let letras: Vec<u8> = bytes.chunks(3).map(|s| s[2]).collect();
        letras.chunk_by(|a, b| a == b).map(|g| format!("{}{}", g.len(), g[0] as char)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn na_mesma_linha_anda_de_lado() {
        let t = tela("", &["❯ corrige o botao"], (2, 17));
        assert_eq!(setas(&t, em(2, 10)), "7D");
        assert_eq!(setas(&t, em(2, 2)), "15D");
        // No sinal, vai para o começo; depois do texto, já está no fim.
        assert_eq!(setas(&t, em(2, 0)), "15D");
        assert_eq!(setas(&t, em(2, 35)), "nada");
        let t = tela("", &["❯ corrige o botao"], (2, 2));
        assert_eq!(setas(&t, em(2, 10)), "8C");
        assert_eq!(setas(&t, em(2, 35)), "15C");
    }

    #[test]
    fn em_outra_linha_passa_pelo_comeco() {
        let t = tela("", &["❯ primeira linha", "  segunda", "", "  quarta"], (5, 8));
        assert_eq!(setas(&t, em(2, 11)), "6D 3A 9C");
        assert_eq!(setas(&t, em(3, 30)), "6D 2A 7C");
        assert_eq!(setas(&t, em(4, 9)), "6D 1A");
        let t = tela("", &["❯ primeira linha", "  segunda"], (2, 4));
        assert_eq!(setas(&t, em(3, 5)), "2D 1B 3C");
    }

    #[test]
    fn letra_larga_e_etiqueta_valem_um_passo() {
        let t = tela("", &["❯ ação 你好 fim"], (2, 15));
        assert_eq!(setas(&t, em(2, 9)), "5D");
        // A segunda metade da letra larga é a mesma letra.
        assert_eq!(setas(&t, em(2, 10)), "5D");
        let t = tela("", &["❯ ve [Pasted text #1 +30 lines] ok"], (2, 34));
        assert_eq!(setas(&t, em(2, 15)), "4D");
        assert_eq!(setas(&t, em(2, 3)), "6D");
        // Colchetes digitados são letras comuns.
        let t = tela("", &["❯ a[10] b"], (2, 9));
        assert_eq!(setas(&t, em(2, 4)), "5D");
    }

    #[test]
    fn com_a_lista_aberta_so_anda_de_lado() {
        let t = tela("", &["❯ primeira linha", "  veja @arq"], (3, 11));
        assert_eq!(setas(&t, em(2, 5)), "21D");
        // O cursor já saiu da menção: ↑ só volta quando a lista sai da tela.
        let t = tela("", &["❯ primeira linha", "  veja @arq"], (3, 2));
        assert_eq!(setas(&t, em(2, 5)), "1A 3C");
        let t = tela("", &["❯ primeira linha", "  veja @arq", "────", "    + arquivo.txt"], (3, 2));
        assert_eq!(setas(&t, em(2, 5)), "12D");
        // A palavra cortada na borda não tem espaço no meio.
        let cheia = format!("❯ {}", "x".repeat(36));
        let t = tela("", &[&cheia, "  xx @a"], (3, 7));
        assert_eq!(setas(&t, em(2, 37)), "6D");
    }

    #[test]
    fn a_sugestao_esmaecida_nao_e_texto() {
        let t = tela("", &["❯ \x1b[2mTry \"refactor\"\x1b[0m"], (2, 2));
        assert_eq!(setas(&t, em(2, 10)), "nada");
    }

    #[test]
    fn fora_da_caixa_nao_faz_nada() {
        let t = tela("", &["❯ corrige o botao"], (2, 17));
        assert_eq!(mover_cursor(&t, em(0, 3)), None);
        assert_eq!(mover_cursor(&t, em(1, 3)), None);
        assert_eq!(mover_cursor(&t, em(4, 3)), None);
        // Uma pergunta do agente e um shell não são a caixa.
        let t = tela("", &[" Rodar o comando?", "❯ 1. Sim", "  2. Nao"], (3, 2));
        assert_eq!(mover_cursor(&t, em(4, 4)), None);
        let mut t = Term::new(Config::default(), &TermSize::new(40, 12), VoidListener);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut t, b"$ git status");
        assert_eq!(mover_cursor(&t, em(0, 4)), None);
    }

    #[test]
    fn quem_pediu_o_mouse_recebe_o_clique_na_caixa() {
        let mouse = "\x1b[?1000h\x1b[?1006h";
        let t = tela(mouse, &["❯ corrige o botao", "  segunda"], (3, 9));
        assert_eq!(mover_cursor(&t, em(2, 10)).unwrap(), b"\x1b[<0;11;3M\x1b[<0;11;3m");
        assert_eq!(mover_cursor(&t, em(0, 3)), None);
        // Com o começo do texto rolado para fora da caixa, também.
        let t = tela(mouse, &["  linha 35", "  linha 36"], (3, 10));
        assert!(mover_cursor(&t, em(2, 4)).is_some());
        let regua = "─── ↑ 34 more ──────────────────────────";
        let t = tela(mouse, &["  linha 1", regua, "  linha 35"], (4, 10));
        assert_eq!(achar_caixa(&t, 4).unwrap().escondidas, 34);
        let t = tela("\x1b[?1000h", &["❯ oi"], (2, 4));
        assert_eq!(mover_cursor(&t, em(2, 2)).unwrap(), b"\x1b[M \x23\x23\x1b[M\x23\x23\x23");
    }
}
