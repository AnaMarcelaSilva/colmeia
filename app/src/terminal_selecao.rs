//! Editar o texto do Claude Code como num campo de texto: o trecho
//! selecionado na caixa dele se apaga, se troca pelo que for digitado ou
//! colado, se recorta e se copia. O Claude Code não tem isso (nele a seleção
//! só copia), então a seleção é da Colmeia, e a edição vira as teclas que ele
//! entende: setas, Delete, Ctrl+U e Ctrl+K.

use std::cmp::Ordering;

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::Term;
use eframe::egui::{Key, Modifiers};

use crate::terminal_clique::{Caixa, RECUO, achar_caixa, parada_em, paradas, passos_de_lado, sequencia_das_setas, setas_ate};

/// Quanto o cursor precisa ficar parado para valer como a resposta do programa.
const PARADO: f64 = 0.12;
/// Quanto esperar pela primeira reação dele, e pelo fim de tudo.
const REACAO: f64 = 0.5;
const DESISTE: f64 = 2.0;
/// Teto de Ctrl+U e Ctrl+K para apagar tudo.
const MAX_LINHAS: usize = 1000;

/// Um pedaço do texto da caixa, entre duas paradas do cursor.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Trecho {
    de: Point,
    ate: Point,
}

/// Apagar um trecho de várias linhas espera o programa: a tela não mostra os
/// espaços no fim de uma linha, e um Delete a mais levaria uma letra de fora.
/// O cursor vai do fim ao começo do trecho contando os passos, e só com ele no
/// lugar certo saem os Deletes, um por passo.
struct Apagando {
    comeco: Point,
    passos: isize,
    limites: (isize, isize),
    inicio: f64,
    partida: Point,
    visto: Point,
    visto_em: f64,
    /// O que foi digitado enquanto isso, para ir depois.
    fila: Vec<u8>,
}

#[derive(Default)]
pub struct Edicao {
    /// A âncora e a ponta da seleção feita com o teclado.
    teclado: Option<(Point, Point)>,
    /// "Selecionar tudo": vale também para as linhas que rolaram para fora.
    tudo: bool,
    /// O trecho selecionado, guardado aqui porque o terminal larga a seleção
    /// quando o programa redesenha a linha, mesmo com o mesmo texto.
    marcado: Option<Trecho>,
    /// As letras do trecho, como estavam. Se a tela mudou por baixo da
    /// seleção, ela não serve mais para apagar.
    foto: String,
    /// Desde quando a tela mostra outra coisa no lugar do trecho.
    mudou_em: Option<f64>,
    /// O arrasto começou dentro da caixa.
    arrasto: bool,
    apagando: Option<Apagando>,
}

impl Edicao {
    /// O arrasto com o mouse começou nesta célula.
    pub fn comecar_arrasto<T>(&mut self, term: &Term<T>, ponto: Point) {
        self.arrasto = caixa_de(term).is_some_and(|c| c.linhas().contains(&ponto.line.0));
    }

    /// Um arrasto que começou na caixa não sai dela, para passar um pouco da
    /// borda não estragar a seleção.
    pub fn prender<T>(&self, term: &Term<T>, ponto: Point, lado: Side) -> (Point, Side) {
        let Some(caixa) = self.arrasto.then(|| caixa_de(term)).flatten() else { return (ponto, lado) };
        let linhas = caixa.linhas();
        if ponto.line.0 < *linhas.start() {
            (Point::new(Line(*linhas.start()), Column(RECUO)), Side::Left)
        } else if ponto.line.0 > *linhas.end() {
            (Point::new(Line(*linhas.end()), term.grid().last_column()), Side::Right)
        } else {
            (ponto, lado)
        }
    }

    /// O mouse mudou a seleção.
    pub fn marcar<T>(&mut self, term: &Term<T>) {
        self.teclado = None;
        self.tudo = false;
        self.guardar(term, selecionado(term));
    }

    fn guardar<T>(&mut self, term: &Term<T>, trecho: Option<Trecho>) {
        self.marcado = trecho;
        self.mudou_em = None;
        self.foto = trecho.zip(caixa_de(term)).map_or_else(String::new, |(t, c)| sem_espacos(&texto(term, &c, t)));
    }

    /// O trecho da caixa que está selecionado, se a tela não mudou desde então.
    fn trecho<T>(&self, term: &Term<T>) -> Option<(Caixa, Trecho)> {
        let trecho = self.marcado?;
        let caixa = caixa_de(term)?;
        let linhas = caixa.linhas();
        let dentro = linhas.contains(&trecho.de.line.0) && linhas.contains(&trecho.ate.line.0);
        (dentro && sem_espacos(&texto(term, &caixa, trecho)) == self.foto).then_some((caixa, trecho))
    }

    /// A cada quadro, devolve ao terminal a seleção que um redesenho tirou, ou
    /// a esquece quando o texto de baixo já é outro (e não só o meio de um
    /// redesenho).
    pub fn manter<T>(&mut self, term: &mut Term<T>, agora: f64) {
        let Some(trecho) = self.marcado else { return };
        if self.trecho(term).is_some() {
            self.mudou_em = None;
            if term.selection.is_none() {
                term.selection = Some(selecao(trecho));
            }
        } else if agora - *self.mudou_em.get_or_insert(agora) > PARADO * 4.0 {
            self.largar(term);
        }
    }

    /// Há um trecho que se pode apagar.
    pub fn editavel<T>(&self, term: &Term<T>) -> bool {
        self.trecho(term).is_some()
    }

    /// O texto do trecho, sem o recuo da caixa nem as quebras que só existem
    /// pela largura do terminal.
    pub fn copiar<T>(&self, term: &Term<T>) -> Option<String> {
        let (caixa, trecho) = self.trecho(term)?;
        Some(texto(term, &caixa, trecho))
    }

    /// Recortar vale quando o que se copia é tudo o que se apaga: com "tudo"
    /// selecionado e linhas fora da tela, a cópia sairia pela metade.
    pub fn recortavel<T>(&self, term: &Term<T>) -> bool {
        self.trecho(term).is_some_and(|(caixa, _)| !self.tudo || caixa.escondidas == 0)
    }

    /// O cursor está na caixa de texto do Claude Code.
    pub fn na_caixa<T>(term: &Term<T>) -> bool {
        caixa_de(term).is_some()
    }

    pub fn pode_selecionar_tudo<T>(&self, term: &Term<T>) -> bool {
        caixa_de(term).is_some_and(|c| tem_texto(term, &c))
    }

    /// Seleciona o texto inteiro da caixa. Falso quando não há texto.
    pub fn selecionar_tudo<T>(&mut self, term: &mut Term<T>) -> bool {
        let Some(caixa) = caixa_de(term).filter(|c| tem_texto(term, c)) else { return false };
        let (primeira, ultima) = (*caixa.linhas().start(), *caixa.linhas().end());
        let fim = ultima_parada(term, ultima);
        self.selecionar(term, Point::new(Line(primeira), Column(RECUO)), fim);
        self.tudo = true;
        true
    }

    /// Shift com as setas, Home e End (e Ctrl, por palavra) selecionam a partir
    /// do cursor, que anda junto. Sem Shift, ← e → largam a seleção na ponta.
    /// Devolve o que mandar ao programa, ou `None` quando a tecla é dele.
    pub fn tecla<T>(&mut self, term: &mut Term<T>, tecla: Key, m: Modifiers) -> Option<Vec<u8>> {
        if m.alt || self.apagando.is_some() {
            return None;
        }
        let caixa = caixa_de(term).filter(|c| tem_texto(term, c))?;
        let cursor = term.grid().cursor.point;
        let trecho = self.trecho(term).map(|(_, t)| t);
        if !m.shift {
            let alvo = match (tecla, trecho?) {
                _ if m.ctrl => return None,
                (Key::ArrowLeft, t) => t.de,
                (Key::ArrowRight, t) => t.ate,
                _ => return None,
            };
            let de = self.teclado.map_or(cursor, |(_, ponta)| ponta);
            self.largar(term);
            return Some(andar(term, &caixa, de, alvo));
        }
        // A ponta guardada vale mais que o cursor da tela, que chega atrasado
        // quando a tecla repete.
        let (ancora, ponta, de) = match (self.teclado, trecho) {
            (Some((ancora, ponta)), _) if trecho.is_some() || ancora == ponta => (ancora, ponta, ponta),
            (_, Some(t)) => (t.de, t.ate, cursor),
            _ => (cursor, cursor, cursor),
        };
        let nova = match tecla {
            Key::ArrowLeft if m.ctrl => palavra(term, &caixa, ponta, -1),
            Key::ArrowRight if m.ctrl => palavra(term, &caixa, ponta, 1),
            Key::ArrowLeft => vizinha(term, &caixa, ponta, -1).unwrap_or(ponta),
            Key::ArrowRight => vizinha(term, &caixa, ponta, 1).unwrap_or(ponta),
            Key::Home if m.ctrl => Point::new(Line(*caixa.linhas().start()), Column(RECUO)),
            Key::End if m.ctrl => ultima_parada(term, *caixa.linhas().end()),
            Key::Home => Point::new(ponta.line, Column(RECUO)),
            Key::End => ultima_parada(term, ponta.line.0),
            // Sozinhos, Shift+↑ e Shift+↓ são do Claude Code (o esforço); com
            // uma seleção em andamento, estendem.
            Key::ArrowUp | Key::ArrowDown if trecho.is_some() && !m.ctrl => {
                let linha = ponta.line.0 + if tecla == Key::ArrowUp { -1 } else { 1 };
                match linha.cmp(caixa.linhas().start()) {
                    Ordering::Less => Point::new(ponta.line, Column(RECUO)),
                    _ if linha > *caixa.linhas().end() => ultima_parada(term, ponta.line.0),
                    _ => parada_em(term, Point::new(Line(linha), ponta.column)),
                }
            }
            _ => return None,
        };
        self.selecionar(term, ancora, nova);
        self.teclado = Some((ancora, nova));
        Some(andar(term, &caixa, de, nova))
    }

    fn selecionar<T>(&mut self, term: &mut Term<T>, a: Point, b: Point) {
        let trecho = (a != b).then(|| Trecho { de: a.min(b), ate: a.max(b) });
        term.selection = trecho.map(selecao);
        self.teclado = None;
        self.tudo = false;
        self.guardar(term, trecho);
    }

    /// Esquece a seleção.
    pub fn largar<T>(&mut self, term: &mut Term<T>) {
        term.selection = None;
        self.marcar(term);
    }

    /// Apaga o trecho selecionado. Devolve o que mandar agora; um trecho de
    /// várias linhas continua em `avancar`. `None` quando não há o que apagar.
    pub fn apagar<T>(&mut self, term: &mut Term<T>, agora: f64) -> Option<Vec<u8>> {
        if self.apagando.is_some() {
            return None;
        }
        let (caixa, Trecho { de, ate }) = self.trecho(term)?;
        let cursor = self.teclado.map_or(term.grid().cursor.point, |(_, ponta)| ponta);
        let tudo = self.tudo;
        self.largar(term);
        if tudo {
            // Cada um apaga até a borda da linha e, de novo, junta com a vizinha.
            // Sobrar não faz mal: sem texto, eles não fazem nada.
            let vezes = 2 * (caixa.linhas().count() + caixa.escondidas).min(MAX_LINHAS) + 4;
            // O Delete no meio não é só mais um: uma fila longa sem sequências de
            // escape o Claude Code toma por texto colado.
            return Some([b"\x15\x1b[3~".repeat(vezes), b"\x0b\x1b[3~".repeat(vezes)].concat());
        }
        if de.line == ate.line {
            let letras = passos_de_lado(term, de, ate).unsigned_abs();
            return Some([andar(term, &caixa, cursor, de), deletes(letras)].concat());
        }
        let passos = -passos_de_lado(term, ate, de);
        let linhas = (ate.line.0 - de.line.0) as isize;
        let saida = [andar(term, &caixa, cursor, ate), de_lado(term, -passos)].concat();
        self.apagando = Some(Apagando {
            comeco: de,
            passos,
            limites: (passos - linhas, passos + 20 * linhas),
            inicio: agora,
            partida: term.grid().cursor.point,
            visto: term.grid().cursor.point,
            visto_em: agora,
            fila: Vec::new(),
        });
        Some(saida)
    }

    /// Está no meio de apagar um trecho: a tela precisa de mais quadros.
    pub fn ocupada(&self) -> bool {
        self.apagando.is_some()
    }

    /// Guarda para depois o que foi digitado enquanto o trecho não sai.
    /// Devolve de volta quando não há espera.
    pub fn enfileirar(&mut self, bytes: Vec<u8>) -> Option<Vec<u8>> {
        match &mut self.apagando {
            Some(a) => {
                a.fila.extend(bytes);
                None
            }
            None => Some(bytes),
        }
    }

    /// Um passo de apagar um trecho de várias linhas, a cada quadro.
    pub fn avancar<T>(&mut self, term: &Term<T>, agora: f64) -> Option<Vec<u8>> {
        let a = self.apagando.as_mut()?;
        let cursor = term.grid().cursor.point;
        if cursor != a.visto {
            (a.visto, a.visto_em) = (cursor, agora);
        }
        let caixa = caixa_de(term);
        let no_texto = caixa.as_ref().is_some_and(|c| c.linhas().contains(&a.comeco.line.0));
        if agora - a.inicio > DESISTE || !no_texto {
            // Não deu para ter certeza: não apaga nada, só entrega o digitado.
            return self.apagando.take().map(|a| a.fila);
        }
        let espera = if a.visto == a.partida && cursor != a.comeco { REACAO } else { PARADO };
        if agora - a.visto_em < espera {
            return None;
        }
        if cursor == a.comeco {
            let a = self.apagando.take()?;
            let certo = (a.limites.0..=a.limites.1).contains(&a.passos);
            let apagar = if certo { deletes(a.passos.unsigned_abs()) } else { Vec::new() };
            return Some([apagar, a.fila].concat());
        }
        let falta = passos_de_lado(term, cursor, a.comeco);
        a.passos -= falta;
        (a.partida, a.visto_em) = (cursor, agora);
        Some(de_lado(term, falta))
    }
}

/// A caixa do Claude Code em que o cursor está.
fn caixa_de<T>(term: &Term<T>) -> Option<Caixa> {
    achar_caixa(term, term.grid().cursor.point.line.0)
}

fn tem_texto<T>(term: &Term<T>, caixa: &Caixa) -> bool {
    caixa.linhas().count() > 1 || paradas(term, *caixa.linhas().start()).len() > 1
}

/// A seleção do terminal em paradas do cursor, quando está toda na caixa.
fn selecionado<T>(term: &Term<T>) -> Option<Trecho> {
    let faixa = term.selection.as_ref()?.to_range(term)?;
    let caixa = caixa_de(term)?;
    let linhas = caixa.linhas();
    if !linhas.contains(&faixa.start.line.0) || !linhas.contains(&faixa.end.line.0) {
        return None;
    }
    let de = parada_em(term, faixa.start);
    let ultimas = paradas(term, faixa.end.line.0);
    let depois = ultimas.iter().find(|c| **c > faixa.end.column.0).or(ultimas.last())?;
    let ate = Point::new(faixa.end.line, Column(*depois));
    (de < ate).then_some(Trecho { de, ate })
}

fn selecao(trecho: Trecho) -> Selection {
    let mut s = Selection::new(SelectionType::Simple, trecho.de, Side::Left);
    s.update(Point::new(trecho.ate.line, trecho.ate.column - 1), Side::Right);
    s
}

/// Os espaços no fim das linhas somem da grade com o cursor longe: para saber
/// se a tela mudou, só as letras contam.
fn sem_espacos(texto: &str) -> String {
    texto.split_whitespace().collect()
}

fn ultima_parada<T>(term: &Term<T>, linha: i32) -> Point {
    Point::new(Line(linha), Column(paradas(term, linha).last().copied().unwrap_or(RECUO)))
}

/// A parada seguinte (`passo` 1) ou a anterior (-1), passando de linha.
fn vizinha<T>(term: &Term<T>, caixa: &Caixa, ponto: Point, passo: i32) -> Option<Point> {
    let p = paradas(term, ponto.line.0);
    if passo < 0 && p.last().is_some_and(|fim| ponto.column.0 > *fim) {
        // Nos espaços do fim da linha, que a grade não mostra mais.
        return Some(Point::new(ponto.line, ponto.column - 1));
    }
    let i = p.iter().rposition(|c| *c <= ponto.column.0).unwrap_or(0);
    let na_linha = if passo > 0 { p.get(i + 1) } else { i.checked_sub(1).and_then(|i| p.get(i)) };
    if let Some(c) = na_linha {
        return Some(Point::new(ponto.line, Column(*c)));
    }
    let linha = ponto.line.0 + passo;
    caixa.linhas().contains(&linha).then(|| if passo > 0 { Point::new(Line(linha), Column(RECUO)) } else { ultima_parada(term, linha) })
}

/// O começo da palavra (-1) ou o fim dela (1), pulando os espaços antes.
fn palavra<T>(term: &Term<T>, caixa: &Caixa, de: Point, passo: i32) -> Point {
    // A letra entre as duas paradas; na passagem de linha, um espaço.
    let espaco = |a: Point, b: Point| {
        let celula = a.min(b);
        a.line != b.line || term.grid()[celula].c.is_whitespace()
    };
    let (mut ponto, mut na_palavra) = (de, false);
    while let Some(proximo) = vizinha(term, caixa, ponto, passo) {
        if espaco(ponto, proximo) {
            if na_palavra {
                break;
            }
        } else {
            na_palavra = true;
        }
        ponto = proximo;
    }
    ponto
}

/// O texto de um trecho. A linha quebrada pela largura volta a ser uma só:
/// é a que não tinha espaço para a primeira palavra da seguinte.
fn texto<T>(term: &Term<T>, caixa: &Caixa, trecho: Trecho) -> String {
    let grid = term.grid();
    let largura = grid.columns() - RECUO;
    let mut saida = String::new();
    for l in trecho.de.line.0..=trecho.ate.line.0 {
        let fim_da_linha = ultima_parada(term, l).column.0;
        let de = if l == trecho.de.line.0 { trecho.de.column.0 } else { RECUO };
        let ate = if l == trecho.ate.line.0 { trecho.ate.column.0 } else { fim_da_linha };
        for c in de..ate.min(grid.columns()) {
            let celula = &grid[Line(l)][Column(c)];
            if !crate::terminal_clique::metade(celula) {
                saida.push(celula.c);
                saida.extend(celula.zerowidth().into_iter().flatten());
            }
        }
        if l < trecho.ate.line.0 && l < *caixa.linhas().end() {
            let seguinte = &grid[Line(l + 1)];
            let palavra = (RECUO..grid.columns()).take_while(|c| !seguinte[Column(*c)].c.is_whitespace()).count();
            if fim_da_linha >= largura {
                continue;
            }
            saida.push(if palavra > 0 && fim_da_linha + 1 + palavra > largura { ' ' } else { '\n' });
        }
    }
    saida
}

/// As teclas que levam o cursor de um ponto a outro da caixa.
fn andar<T>(term: &Term<T>, caixa: &Caixa, de: Point, ate: Point) -> Vec<u8> {
    sequencia_das_setas(term, &setas_ate(term, caixa, de, ate))
}

fn de_lado<T>(term: &Term<T>, passos: isize) -> Vec<u8> {
    sequencia_das_setas(term, &[(if passos < 0 { b'D' } else { b'C' }, passos.unsigned_abs())])
}

fn deletes(vezes: usize) -> Vec<u8> {
    b"\x1b[3~".repeat(vezes)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::terminal_clique::testes::{em, tela};
    use alacritty_terminal::event::VoidListener;

    const SHIFT: Modifiers = Modifiers::SHIFT;

    /// O que foi mandado, em letras: "3D 5x" (x é Delete).
    fn teclas(bytes: &[u8]) -> String {
        let s = String::from_utf8_lossy(bytes).replace("\x1b[3~", "x").replace("\x1b[", "");
        let letras: Vec<char> = s.chars().collect();
        letras.chunk_by(|a, b| a == b).map(|g| format!("{}{}", g.len(), g[0])).collect::<Vec<_>>().join(" ")
    }

    fn arrastar(t: &mut Term<VoidListener>, de: Point, ate: Point) -> Edicao {
        let mut e = Edicao::default();
        e.comecar_arrasto(t, de);
        let (ponto, lado) = e.prender(t, ate, Side::Right);
        let mut s = Selection::new(SelectionType::Simple, de, Side::Left);
        s.update(ponto, lado);
        t.selection = Some(s);
        e.marcar(t);
        e
    }

    fn mover(t: &mut Term<VoidListener>, linha: i32, coluna: usize) {
        t.grid_mut().cursor.point = em(linha, coluna);
    }

    #[test]
    fn apaga_o_trecho_de_uma_linha() {
        let mut t = tela("", &["❯ corrige o botao"], (2, 17));
        let mut e = arrastar(&mut t, em(2, 10), em(2, 11));
        assert_eq!(e.copiar(&t).unwrap(), "o ");
        assert_eq!(teclas(&e.apagar(&mut t, 0.0).unwrap()), "7D 2x");
        assert!(t.selection.is_none() && !e.ocupada());
        assert_eq!(e.apagar(&mut t, 0.0), None);
    }

    #[test]
    fn varias_linhas_so_apagam_com_o_cursor_no_lugar() {
        // Dois espaços que a tela não mostra no fim da primeira linha.
        let mut t = tela("", &["❯ primeira", "  segunda"], (3, 9));
        let mut e = arrastar(&mut t, em(2, 6), em(3, 4));
        assert_eq!(e.copiar(&t).unwrap(), "eira\nseg");
        // Do fim ao começo do trecho: 3 letras, a quebra e 4 letras.
        assert_eq!(teclas(&e.apagar(&mut t, 0.0).unwrap()), "12D");
        assert!(e.ocupada());
        assert_eq!(e.enfileirar(b"oi".to_vec()), None);
        assert_eq!(e.avancar(&t, 0.1), None);
        // Os espaços comeram dois passos: faltam dois.
        mover(&mut t, 2, 8);
        assert_eq!(e.avancar(&t, 0.2), None);
        assert_eq!(teclas(&e.avancar(&t, 0.4).unwrap()), "2D");
        mover(&mut t, 2, 6);
        assert_eq!(e.avancar(&t, 0.45), None);
        let fim = e.avancar(&t, 0.6).unwrap();
        assert_eq!(fim, [deletes(10), b"oi".to_vec()].concat());
        assert!(!e.ocupada());
    }

    #[test]
    fn a_selecao_sobrevive_ao_redesenho() {
        let mut t = tela("", &["❯ corrige o botao"], (2, 17));
        let mut e = arrastar(&mut t, em(2, 10), em(2, 11));
        t.selection = None;
        assert!(e.editavel(&t));
        e.manter(&mut t, 0.0);
        assert!(t.selection.is_some());
        // No meio de um redesenho ela espera; com outro texto no lugar, acaba.
        t.selection = None;
        t.grid_mut()[em(2, 10)].c = 'z';
        e.manter(&mut t, 1.0);
        t.grid_mut()[em(2, 10)].c = 'o';
        e.manter(&mut t, 1.1);
        assert!(t.selection.is_some());
        t.grid_mut()[em(2, 10)].c = 'z';
        e.manter(&mut t, 2.0);
        e.manter(&mut t, 3.0);
        assert!(t.selection.is_none());
    }

    #[test]
    fn sem_certeza_nao_apaga() {
        let mut t = tela("", &["❯ primeira", "  segunda"], (3, 9));
        let mut e = arrastar(&mut t, em(2, 6), em(3, 4));
        e.apagar(&mut t, 0.0).unwrap();
        e.enfileirar(b"oi".to_vec());
        assert_eq!(e.avancar(&t, 2.5).unwrap(), b"oi");
        // A tela mudou por baixo da seleção.
        let mut t = tela("", &["❯ corrige o botao"], (2, 17));
        let mut e = arrastar(&mut t, em(2, 10), em(2, 11));
        t.grid_mut()[em(2, 10)].c = 'z';
        assert_eq!(e.apagar(&mut t, 0.0), None);
    }

    #[test]
    fn seleciona_com_o_teclado() {
        let mut t = tela("", &["❯ corrige o botao", "  de salvar"], (3, 11));
        let mut e = Edicao::default();
        assert_eq!(teclas(&e.tecla(&mut t, Key::ArrowLeft, SHIFT).unwrap()), "1D");
        // O cursor da tela ainda não andou: conta a partir da ponta.
        assert_eq!(teclas(&e.tecla(&mut t, Key::ArrowLeft, SHIFT | Modifiers::CTRL).unwrap()), "5D");
        assert_eq!(e.copiar(&t).unwrap(), "salvar");
        assert_eq!(teclas(&e.tecla(&mut t, Key::ArrowUp, SHIFT).unwrap()), "3D 1A 3C");
        assert_eq!(e.copiar(&t).unwrap(), "rige o botao\nde salvar");
        assert_eq!(teclas(&e.tecla(&mut t, Key::Home, SHIFT).unwrap()), "3D");
        // Sem Shift, a seta larga a seleção na ponta.
        assert_eq!(teclas(&e.tecla(&mut t, Key::ArrowRight, Modifiers::NONE).unwrap()), "1B 9C");
        assert!(t.selection.is_none());
        // Ir e voltar deixa sem seleção.
        let mut e = Edicao::default();
        e.tecla(&mut t, Key::ArrowLeft, SHIFT);
        e.tecla(&mut t, Key::ArrowRight, SHIFT);
        assert!(t.selection.is_none());
    }

    #[test]
    fn os_espacos_do_fim_da_linha_contam() {
        // "botao  ", com o cursor depois dos dois espaços.
        let mut t = tela("", &["❯ corrige o botao"], (2, 19));
        let mut e = Edicao::default();
        assert_eq!(teclas(&e.tecla(&mut t, Key::ArrowLeft, SHIFT).unwrap()), "1D");
        mover(&mut t, 2, 18);
        assert_eq!(teclas(&e.tecla(&mut t, Key::ArrowLeft, SHIFT | Modifiers::CTRL).unwrap()), "6D");
        mover(&mut t, 2, 12);
        assert_eq!(teclas(&e.apagar(&mut t, 0.0).unwrap()), "7x");
    }

    #[test]
    fn as_teclas_do_claude_code_continuam_dele() {
        let mut t = tela("", &["❯ corrige"], (2, 9));
        let mut e = Edicao::default();
        assert_eq!(e.tecla(&mut t, Key::ArrowUp, SHIFT), None);
        assert_eq!(e.tecla(&mut t, Key::ArrowLeft, Modifiers::NONE), None);
        assert_eq!(e.tecla(&mut t, Key::A, Modifiers::CTRL), None);
        let mut t = tela("", &["❯ "], (2, 2));
        assert_eq!(e.tecla(&mut t, Key::ArrowLeft, SHIFT), None);
        assert!(!e.selecionar_tudo(&mut t));
    }

    #[test]
    fn seleciona_e_apaga_tudo() {
        let mut t = tela("", &["❯ um", "", "  tres"], (3, 2));
        let mut e = Edicao::default();
        assert!(e.selecionar_tudo(&mut t));
        assert_eq!(e.copiar(&t).unwrap(), "um\n\ntres");
        assert!(e.recortavel(&t));
        assert_eq!(e.apagar(&mut t, 0.0).unwrap(), [b"\x15\x1b[3~".repeat(10), b"\x0b\x1b[3~".repeat(10)].concat());
    }

    #[test]
    fn a_quebra_da_largura_nao_entra_na_copia() {
        let mut t = tela("", &["❯ uma frase comprida que passou da", "  largura", "  outra"], (4, 7));
        let mut e = Edicao::default();
        e.selecionar_tudo(&mut t);
        assert_eq!(e.copiar(&t).unwrap(), "uma frase comprida que passou da largura\noutra");
    }

    #[test]
    fn o_arrasto_nao_sai_da_caixa_e_fora_dela_so_copia() {
        let mut t = tela("", &["❯ um", "  dois"], (3, 6));
        let e = arrastar(&mut t, em(2, 3), em(5, 10));
        assert_eq!(e.copiar(&t).unwrap(), "m\ndois");
        let e = arrastar(&mut t, em(0, 0), em(0, 7));
        assert_eq!(e.copiar(&t), None);
        assert_eq!(t.selection_to_string().unwrap(), "resposta");
        assert!(!e.editavel(&t));
    }
}
