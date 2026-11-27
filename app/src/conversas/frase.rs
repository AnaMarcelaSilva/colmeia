//! A frase de uma conversa como texto rico: parágrafos, itens de lista com a
//! bolinha, um título curto em seminegrito, **negrito**, `código` e as
//! tabelas que a conversa guardou (as linhas "│a│b│"). O mesmo desenho da
//! abelha fixa, nas cores da tela.

use std::sync::Arc;

use canal::conversa;
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::tema::{cores, forte};

/// Uma parte da frase pronta para desenhar: o texto corrido ou uma tabela.
pub enum Parte {
    Texto(Arc<egui::Galley>),
    Tabela(TabelaPronta),
}

impl Parte {
    pub fn tamanho(&self) -> egui::Vec2 {
        match self {
            Parte::Texto(g) => g.size(),
            Parte::Tabela(t) => vec2(t.largura, t.altura),
        }
    }
}

/// A tabela medida: a largura de cada coluna, as células de cada linha com a
/// altura dela, e o tamanho todo.
pub struct TabelaPronta {
    colunas: Vec<f32>,
    linhas: Vec<(Vec<Arc<egui::Galley>>, f32)>,
    largura: f32,
    altura: f32,
}

/// As folgas dentro da célula, dos lados e em cima e embaixo.
const FOLGA_CELULA: egui::Vec2 = vec2(8.0, 5.0);
/// O espaço entre as partes de uma frase (um texto e uma tabela).
pub const ENTRE_PARTES: f32 = 8.0;

/// Uma linha curta sem pontuação no fim, começando em maiúscula: o título
/// que o agente põe antes de um bloco.
fn titulo_curto(l: &str) -> bool {
    l.chars().count() <= 60
        && l.chars().next().is_some_and(char::is_uppercase)
        && !l.ends_with(['.', ',', ';', ':', '!', '?', '…', ')'])
        && !l.contains('`')
        && !l.contains("**")
}

/// Os trechos de uma linha: o comum, o **negrito** e o `código`. Um marcador
/// sem par fica como veio.
fn trechos(l: &str, job: &mut egui::text::LayoutJob, comum: &egui::text::TextFormat, negrito: &egui::text::TextFormat, codigo: &egui::text::TextFormat) {
    let mut resto = l;
    while !resto.is_empty() {
        let (i, marca) = match (resto.find("**"), resto.find('`')) {
            (Some(n), Some(c)) if n <= c => (n, "**"),
            (Some(n), None) => (n, "**"),
            (_, Some(c)) => (c, "`"),
            (None, None) => {
                job.append(resto, 0.0, comum.clone());
                break;
            }
        };
        let depois = &resto[i + marca.len()..];
        match depois.find(marca) {
            Some(fim) if fim > 0 => {
                if i > 0 {
                    job.append(&resto[..i], 0.0, comum.clone());
                }
                job.append(&depois[..fim], 0.0, if marca == "**" { negrito.clone() } else { codigo.clone() });
                resto = &depois[fim + marca.len()..];
            }
            _ => {
                job.append(&resto[..i + marca.len()], 0.0, comum.clone());
                resto = depois;
            }
        }
    }
}

/// Uma frase como o agente escreveu, com a estrutura que o terminal mostrou.
fn texto_rico(texto: &str, normal: f32, cor: Color32, largura: f32) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let p = cores();
    let mut job = LayoutJob::default();
    job.wrap.max_width = largura;
    let linhas: Vec<&str> = texto.split('\n').collect();
    let varias = linhas.len() > 1;
    let comum = TextFormat { font_id: FontId::proportional(normal), color: cor, line_height: Some(normal * 1.5), ..Default::default() };
    let negrito = TextFormat { font_id: forte(normal), ..comum.clone() };
    let codigo = TextFormat { font_id: FontId::new(normal * 0.92, FontFamily::Monospace), background: p.realce, ..comum.clone() };
    // A linha vazia entre parágrafos: uma linha baixa.
    let vazia = TextFormat { font_id: FontId::proportional(normal * 0.5), line_height: Some(normal * 0.7), ..comum.clone() };
    let marcador = TextFormat { color: p.destaque, ..comum.clone() };
    for (i, linha) in linhas.iter().enumerate() {
        let l = linha.trim();
        let ultima = i + 1 == linhas.len();
        if l.is_empty() {
            if !ultima {
                job.append("\n", 0.0, vazia.clone());
            }
            continue;
        }
        let (item, l) = match conversa::marcador_de_lista(l) {
            Some((m, resto)) => {
                job.append(&format!("{m} "), 6.0, marcador.clone());
                (true, resto)
            }
            None => (false, l),
        };
        if !item && varias && titulo_curto(l) {
            job.append(l, 0.0, negrito.clone());
        } else {
            trechos(l, &mut job, &comum, &negrito, &codigo);
        }
        if !ultima {
            job.append("\n", 0.0, comum.clone());
        }
    }
    job
}

/// As partes da frase: os trechos de texto corrido e, entre eles, as tabelas.
fn partes_da_frase(texto: &str) -> Vec<Result<String, Vec<Vec<String>>>> {
    let mut partes: Vec<Result<String, Vec<Vec<String>>>> = Vec::new();
    let mut corrido: Vec<&str> = Vec::new();
    let mut tabela: Vec<&str> = Vec::new();
    let fechar_texto = |corrido: &mut Vec<&str>, partes: &mut Vec<_>| {
        let texto = corrido.join("\n");
        let texto = texto.trim_matches('\n');
        if !texto.is_empty() {
            partes.push(Ok(texto.to_string()));
        }
        corrido.clear();
    };
    let fechar_tabela = |tabela: &mut Vec<&str>, partes: &mut Vec<_>| {
        let linhas = conversa::tabela(tabela);
        if !linhas.is_empty() {
            partes.push(Err(linhas));
        }
        tabela.clear();
    };
    for l in texto.split('\n') {
        let de_tabela = l == "├" || (l.starts_with('│') && l.ends_with('│') && l.len() > 1);
        if de_tabela {
            if tabela.is_empty() {
                fechar_texto(&mut corrido, &mut partes);
            }
            tabela.push(l);
        } else {
            if !tabela.is_empty() {
                fechar_tabela(&mut tabela, &mut partes);
            }
            corrido.push(l);
        }
    }
    fechar_texto(&mut corrido, &mut partes);
    fechar_tabela(&mut tabela, &mut partes);
    partes
}

/// Uma célula da tabela, em seminegrito inteiro no cabeçalho.
fn celula(texto: &str, tamanho: f32, cor: Color32, largura: f32, cabecalho: bool) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let p = cores();
    let mut job = LayoutJob::default();
    job.wrap.max_width = largura;
    let comum = TextFormat { font_id: FontId::proportional(tamanho), color: cor, line_height: Some(tamanho * 1.4), ..Default::default() };
    let negrito = TextFormat { font_id: forte(tamanho), ..comum.clone() };
    let codigo = TextFormat { font_id: FontId::new(tamanho * 0.92, FontFamily::Monospace), background: p.realce, ..comum.clone() };
    trechos(texto, &mut job, if cabecalho { &negrito } else { &comum }, &negrito, &codigo);
    job
}

/// Mede a tabela: cada coluna fica na largura do que tem de mais comprido.
/// Se não cabe tudo, as colunas encolhem na proporção do que têm de sobra
/// (nenhuma fica mais estreita que a sua palavra mais comprida) e o texto
/// quebra dentro da célula; se nem assim cabe, dividem a largura.
fn medir_tabela(pintor: &egui::Painter, linhas: &[Vec<String>], tamanho: f32, cor: Color32, largura_max: f32) -> TabelaPronta {
    let n = linhas.iter().map(Vec::len).max().unwrap_or(0);
    let folga = FOLGA_CELULA.x * 2.0;
    let mut colunas = vec![0.0f32; n];
    let mut minimas = vec![0.0f32; n];
    for (i, l) in linhas.iter().enumerate() {
        for (c, texto) in l.iter().enumerate() {
            let g = pintor.layout_job(celula(texto, tamanho, cor, f32::INFINITY, i == 0));
            colunas[c] = colunas[c].max(g.size().x + folga);
            for palavra in texto.split_whitespace() {
                let g = pintor.layout_job(celula(palavra, tamanho, cor, f32::INFINITY, i == 0));
                minimas[c] = minimas[c].max(g.size().x + folga);
            }
        }
    }
    let total: f32 = colunas.iter().sum();
    if total > largura_max && total > 0.0 {
        let falta = total - largura_max;
        let sobra: f32 = colunas.iter().zip(&minimas).map(|(c, m)| (c - m).max(0.0)).sum();
        if sobra >= falta {
            for (c, m) in colunas.iter_mut().zip(&minimas) {
                *c -= falta * (*c - *m).max(0.0) / sobra;
            }
        } else {
            let total_min: f32 = minimas.iter().sum::<f32>().max(1.0);
            for (c, m) in colunas.iter_mut().zip(&minimas) {
                *c = (*m / total_min * largura_max).max(folga + 16.0);
            }
        }
    }
    let mut pronta = TabelaPronta { linhas: Vec::new(), largura: colunas.iter().sum(), altura: 0.0, colunas };
    for (i, l) in linhas.iter().enumerate() {
        let celulas: Vec<Arc<egui::Galley>> =
            l.iter().enumerate().map(|(c, texto)| pintor.layout_job(celula(texto, tamanho, cor, pronta.colunas[c] - folga, i == 0))).collect();
        let alto = celulas.iter().map(|g| g.size().y).fold(0.0, f32::max) + FOLGA_CELULA.y * 2.0;
        pronta.altura += alto;
        pronta.linhas.push((celulas, alto));
    }
    pronta
}

/// Desenha a tabela medida: o cabeçalho num fundo leve, os fios finos entre
/// as linhas e as colunas, a borda arredondada em volta.
fn desenhar_tabela(pintor: &egui::Painter, pos: Pos2, t: &TabelaPronta, cor: Color32) {
    let p = cores();
    let caixa = Rect::from_min_size(pos, vec2(t.largura, t.altura));
    if let Some((_, alto)) = t.linhas.first() {
        let cabecalho = Rect::from_min_size(pos, vec2(t.largura, *alto));
        pintor.rect_filled(cabecalho, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, p.realce);
    }
    let fio = Stroke::new(1.0, p.borda.gamma_multiply(0.7));
    let mut y = pos.y;
    for (i, (celulas, alto)) in t.linhas.iter().enumerate() {
        if i > 0 {
            pintor.hline(caixa.x_range(), y, fio);
        }
        let mut x = pos.x;
        for (c, g) in celulas.iter().enumerate() {
            if c > 0 {
                pintor.vline(x, egui::Rangef::new(y, y + alto), fio);
            }
            pintor.galley(pos2(x + FOLGA_CELULA.x, y + FOLGA_CELULA.y), g.clone(), cor);
            x += t.colunas[c];
        }
        y += alto;
    }
    pintor.rect_stroke(caixa, CornerRadius::same(6), Stroke::new(1.0, p.borda), StrokeKind::Inside);
}

/// A frase medida em partes, na largura dada: o texto corrido e as tabelas.
pub fn montar_frase(pintor: &egui::Painter, texto: &str, normal: f32, cor: Color32, largura: f32) -> Vec<Parte> {
    partes_da_frase(texto)
        .into_iter()
        .map(|p| match p {
            Ok(t) => Parte::Texto(pintor.layout_job(texto_rico(&t, normal, cor, largura))),
            Err(linhas) => Parte::Tabela(medir_tabela(pintor, &linhas, normal * 0.93, cor, largura)),
        })
        .collect()
}

/// A altura das partes empilhadas, com o espaço entre elas.
pub fn altura_das_partes(partes: &[Parte]) -> f32 {
    partes.iter().map(|p| p.tamanho().y).sum::<f32>() + ENTRE_PARTES * partes.len().saturating_sub(1) as f32
}

/// A largura da parte mais larga.
pub fn largura_das_partes(partes: &[Parte]) -> f32 {
    partes.iter().map(|p| p.tamanho().x).fold(0.0, f32::max)
}

/// Um texto já medido como rótulo selecionável em `rect`: dá para arrastar
/// o mouse por cima, de uma frase à outra, e copiar com Ctrl+C.
/// O lugar já foi reservado por quem chama: o rótulo vai num filho que não
/// ocupa espaço (com `ui.put`, o cursor voltaria para o fim deste texto e o
/// bloco seguinte subiria por cima de uma tabela abaixo dele).
pub fn texto_selecionavel(ui: &mut egui::Ui, rect: Rect, g: Arc<egui::Galley>) {
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    filho.add(egui::Label::new(egui::WidgetText::Galley(g)).selectable(true));
}

/// Desenha as partes de cima para baixo a partir de `pos`, com o texto
/// corrido selecionável.
pub fn mostrar_partes(ui: &mut egui::Ui, pos: Pos2, partes: Vec<Parte>, cor: Color32) {
    let mut y = pos.y;
    for p in partes {
        let alto = p.tamanho().y;
        match p {
            Parte::Texto(g) => texto_selecionavel(ui, Rect::from_min_size(pos2(pos.x, y), g.size()), g),
            Parte::Tabela(t) => desenhar_tabela(ui.painter(), pos2(pos.x, y), &t, cor),
        }
        y += alto + ENTRE_PARTES;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn titulo_curto_e_so_a_linha_sem_pontuacao() {
        assert!(titulo_curto("O que foi feito"));
        assert!(!titulo_curto("Rotina criada e já rodada uma vez como marco."));
        assert!(!titulo_curto("veja o `arquivo`"));
    }

    #[test]
    fn partes_separam_texto_e_tabela() {
        let partes = partes_da_frase("Veja:\n│a│b│\n├\n│1│2│\ne pronto");
        assert_eq!(partes.len(), 3);
        assert!(partes[0].is_ok());
        assert!(partes[1].is_err());
        assert_eq!(partes[2].as_ref().unwrap(), "e pronto");
    }
}
