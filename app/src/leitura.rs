//! A leitura de documentos na aba Arquivos: o markdown formatado numa
//! coluna centralizada, com o índice dos títulos à direita (clicar pula até
//! ele) e uma barra embaixo com o título em que se está, as palavras e o
//! tempo de leitura.
//!
//! O tema da leitura é à parte do app (o "Aa" do cabeçalho): igual ao app,
//! escuro, claro ou sépia, com o tamanho da letra e a largura da coluna. Vale
//! também para o código, e fica guardado no perfil.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::api;
use crate::lousa::desenho::{self, Peca, Tinta};
use crate::lousa::markdown::{self, Bloco, Marcador};
use crate::tema::{self, Paleta, forte, misturar};

/// O tema da leitura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemaLeitura {
    App,
    Escuro,
    Claro,
    Sepia,
}

impl TemaLeitura {
    const TODOS: [TemaLeitura; 4] = [TemaLeitura::App, TemaLeitura::Escuro, TemaLeitura::Claro, TemaLeitura::Sepia];

    fn chave(self) -> &'static str {
        match self {
            TemaLeitura::App => "app",
            TemaLeitura::Escuro => "escuro",
            TemaLeitura::Claro => "claro",
            TemaLeitura::Sepia => "leitura",
        }
    }

    fn nome(self) -> &'static str {
        match self {
            TemaLeitura::App => "Igual ao app",
            TemaLeitura::Escuro => "Escuro",
            TemaLeitura::Claro => "Claro",
            TemaLeitura::Sepia => "Leitura (sépia)",
        }
    }

    fn paleta(self) -> &'static Paleta {
        match self {
            TemaLeitura::App => tema::cores(),
            TemaLeitura::Escuro => &tema::ESCURO,
            TemaLeitura::Claro => &tema::CLARO,
            TemaLeitura::Sepia => &tema::LEITURA,
        }
    }
}

/// Como o texto lido aparece: o tema, o tamanho da letra e a largura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preferencia {
    pub tema: TemaLeitura,
    pub letra: u8,
    pub larga: bool,
}

pub const LETRA_PADRAO: u8 = 16;
const LETRA_MIN: u8 = 13;
const LETRA_MAX: u8 = 22;

impl Preferencia {
    pub const PADRAO: Preferencia = Preferencia { tema: TemaLeitura::App, letra: LETRA_PADRAO, larga: false };

    /// Lê "tema;letra;largura" (como o núcleo guarda); o que não se entende fica no padrão.
    pub fn ler(v: &str) -> Preferencia {
        let mut p = Preferencia::PADRAO;
        let partes: Vec<&str> = v.split(';').collect();
        if let [t, l, w] = partes[..] {
            if let Some(tema) = TemaLeitura::TODOS.into_iter().find(|x| x.chave() == t) {
                p.tema = tema;
            }
            if let Ok(letra) = l.parse::<u8>() {
                p.letra = letra.clamp(LETRA_MIN, LETRA_MAX);
            }
            p.larga = w == "larga";
        }
        p
    }

    pub fn chave(&self) -> String {
        format!("{};{};{}", self.tema.chave(), self.letra, if self.larga { "larga" } else { "estreita" })
    }
}

/// A preferência em uso e o perfil em que ela se grava.
static ATUAL: Mutex<(i64, Preferencia)> = Mutex::new((0, Preferencia::PADRAO));

/// Ao entrar num perfil: a preferência dele.
pub fn carregar(perfil: i64, guardada: &str) {
    *ATUAL.lock().unwrap_or_else(|e| e.into_inner()) = (perfil, Preferencia::ler(guardada));
}

pub fn preferencia() -> Preferencia {
    ATUAL.lock().unwrap_or_else(|e| e.into_inner()).1
}

/// Troca a preferência e grava no perfil (numa thread: a tela não espera).
fn mudar(nova: Preferencia) {
    let perfil = {
        let mut a = ATUAL.lock().unwrap_or_else(|e| e.into_inner());
        a.1 = nova;
        a.0
    };
    if perfil > 0 {
        let chave = nova.chave();
        std::thread::spawn(move || {
            let _ = api::definir_leitura(perfil, &chave);
        });
    }
}

/// As cores da leitura agora.
pub fn paleta() -> &'static Paleta {
    preferencia().tema.paleta()
}

/// O tamanho da letra agora (o código acompanha, um pouco menor).
pub fn letra() -> f32 {
    preferencia().letra as f32
}

/// A tinta do texto lido, na paleta `p`.
fn tinta(p: &Paleta) -> Tinta {
    Tinta { texto: p.texto, secundaria: p.suave, linha: p.borda, recuo: misturar(p.fundo, p.texto, 0.08), papel: p.fundo }
}

/// O fundo dos blocos de código e dos diagramas.
pub fn fundo_do_bloco(p: &Paleta) -> Color32 {
    misturar(p.fundo, p.texto, 0.045)
}

/// Um título do documento, para o índice: o nível, o texto e onde começa.
#[derive(Clone, Debug)]
pub struct Titulo {
    pub nivel: u8,
    pub texto: String,
    pub y: f32,
}

/// Um diagrama do documento: onde fica (na coluna) e o que é.
#[derive(Clone, Debug)]
pub struct LugarDiagrama {
    pub rect: Rect,
    pub lingua: String,
    pub texto: String,
}

/// O documento montado numa largura: as peças, a altura, os títulos, os
/// diagramas e as palavras.
#[derive(Default)]
pub struct Documento {
    pub pecas: Vec<Peca>,
    pub altura: f32,
    pub titulos: Vec<Titulo>,
    pub diagramas: Vec<LugarDiagrama>,
    pub palavras: usize,
}

/// A altura reservada a um diagrama antes de ele ser desenhado.
pub const ALTURA_DIAGRAMA: f32 = 260.0;

/// Margem da coluna de texto dentro da leitura.
const MARGEM: f32 = 48.0;
const LARGURA_INDICE: f32 = 230.0;
const ALTURA_RODAPE: f32 = 30.0;

/// Se o índice cabe ao lado do texto.
fn com_indice(largura: f32) -> bool {
    largura >= 880.0
}

/// A largura da coluna de texto na leitura de `largura` px.
pub fn largura_do_texto(largura: f32) -> f32 {
    let pref = preferencia();
    let area = if com_indice(largura) { largura - LARGURA_INDICE } else { largura };
    let ideal = pref.letra as f32 * if pref.larga { 62.0 } else { 44.0 };
    ideal.min(area - 2.0 * MARGEM).max(120.0)
}

/// O tamanho (em pixels da página) de um diagrama já desenhado, se houver.
pub type TamanhoDiagrama<'a> = dyn Fn(&str, &str) -> Option<egui::Vec2> + 'a;

/// A altura da caixa do diagrama na coluna: a da imagem (que não cresce
/// além do tamanho dela) ou, antes de chegar, a de espera.
fn altura_do_diagrama(tamanho: Option<egui::Vec2>, largura: f32) -> f32 {
    match tamanho {
        Some(t) if t.x > 0.0 => t.y * (largura / t.x).min(1.0),
        _ => ALTURA_DIAGRAMA,
    }
}

/// Monta os blocos na `largura`, com a letra `l` e as cores `p`.
pub fn compor(pintor: &egui::Painter, blocos: &[Bloco], p: &Paleta, largura: f32, l: f32, tamanho: &TamanhoDiagrama) -> Documento {
    let t = tinta(p);
    let mut d = Documento::default();
    let mut y = 0.0;
    let entrelinha = l * 1.65;
    let zt = l / 14.0;
    let mut anterior: Option<&Bloco> = None;
    for bloco in blocos {
        match bloco {
            Bloco::Titulo(nivel, trechos) => {
                let (tamanho, antes, depois) = match nivel {
                    1 => (l * 1.75, l * 2.0, l * 0.7),
                    2 => (l * 1.3, l * 1.8, l * 0.55),
                    3 => (l * 1.1, l * 1.4, l * 0.4),
                    _ => (l, l * 1.2, l * 0.3),
                };
                if anterior.is_some() {
                    y += antes;
                }
                let cor = if *nivel >= 4 { p.suave } else { p.texto };
                let g = pintor.layout_job(desenho::job(pintor, trechos, tamanho, true, cor, zt, largura, Some(tamanho * 1.25)));
                d.titulos.push(Titulo { nivel: *nivel, texto: markdown::texto_simples(trechos), y });
                let altura = g.size().y;
                desenho::texto_com_codigo(&mut d.pecas, g, vec2(0.0, y), tamanho, true, &t, zt);
                y += altura + depois;
            }
            Bloco::Paragrafo(linhas) => {
                // Linhas seguidas do documento são uma frase só, como no markdown.
                let mut juntas = Vec::new();
                for (i, linha) in linhas.iter().enumerate() {
                    if i > 0 {
                        juntas.push(markdown::Trecho { texto: " ".into(), ..Default::default() });
                    }
                    juntas.extend(linha.iter().cloned());
                }
                d.palavras += palavras(&juntas);
                let g = pintor.layout_job(desenho::job(pintor, &juntas, l, false, p.texto, zt, largura, Some(entrelinha)));
                let altura = g.size().y;
                desenho::texto_com_codigo(&mut d.pecas, g, vec2(0.0, y), l, false, &t, zt);
                y += altura + l * 0.8;
            }
            Bloco::Item { nivel, marcador, trechos } => {
                let x = l * 1.4 * *nivel as f32;
                let texto_x = x + l * 1.4;
                let cor = if matches!(marcador, Marcador::Caixa(true)) { p.suave } else { p.texto };
                d.palavras += palavras(trechos);
                let g = pintor.layout_job(desenho::job(pintor, trechos, l, false, cor, zt, largura - texto_x, Some(entrelinha)));
                let primeira = g.rows.first().map_or(entrelinha, |r| r.rect().height());
                match marcador {
                    Marcador::Ponto => {
                        let raio = (l * 0.16).max(2.0);
                        d.pecas.push(Peca::Fundo {
                            rect: Rect::from_center_size(pos2(x + l * 0.45, y + primeira / 2.0 - l * 0.12), vec2(raio * 2.0, raio * 2.0)),
                            cor: p.suave,
                            raio,
                        });
                    }
                    Marcador::Numero(n) => {
                        let m = pintor.layout_no_wrap(format!("{n}."), FontId::proportional(l * 0.92), p.suave);
                        let dy = (primeira - m.size().y) / 2.0;
                        d.pecas.push(Peca::Texto { pos: vec2(x, y + dy), galeria: m, letra: l, titulo: false });
                    }
                    Marcador::Caixa(marcada) => {
                        let lado = l * 0.85;
                        let caixa = Rect::from_min_size(pos2(x, y + (primeira - lado) / 2.0 - l * 0.1), vec2(lado, lado));
                        d.pecas.push(Peca::Caixa { rect: caixa, marcada: *marcada, tinta: if *marcada { p.destaque } else { p.suave }, papel: p.fundo });
                    }
                }
                let altura = g.size().y;
                desenho::texto_com_codigo(&mut d.pecas, g, vec2(texto_x, y), l, false, &t, zt);
                y += altura + l * 0.3;
            }
            Bloco::Citacao(linhas) => {
                let topo = y;
                y += l * 0.15;
                for linha in linhas {
                    d.palavras += palavras(linha);
                    let g = pintor.layout_job(desenho::job(pintor, linha, l, false, p.suave, zt, largura - l * 1.3, Some(entrelinha)));
                    let altura = g.size().y;
                    desenho::texto_com_codigo(&mut d.pecas, g, vec2(l * 1.3, y), l, false, &t, zt);
                    y += altura;
                }
                y += l * 0.15;
                d.pecas.push(Peca::Fundo {
                    rect: Rect::from_min_size(pos2(0.0, topo), vec2(3.0, y - topo)),
                    cor: misturar(p.fundo, p.destaque, 0.55),
                    raio: 1.5,
                });
                y += l * 0.8;
            }
            Bloco::Codigo(texto) => {
                if matches!(anterior, Some(Bloco::Item { .. })) {
                    y += l * 0.4;
                }
                let folga = l * 0.9;
                let mut j = egui::text::LayoutJob {
                    wrap: egui::text::TextWrapping { max_width: largura - 2.0 * folga, max_rows: 400, break_anywhere: true, ..Default::default() },
                    ..Default::default()
                };
                let fonte = FontId::monospace(l * 0.82);
                let mut f = egui::TextFormat::simple(fonte, p.texto);
                f.line_height = Some(l * 1.35);
                j.append(if texto.is_empty() { " " } else { texto }, 0.0, f);
                let g = pintor.layout_job(j);
                let caixa = Rect::from_min_size(pos2(0.0, y), vec2(largura, g.size().y + 2.0 * folga * 0.8));
                d.pecas.push(Peca::Fundo { rect: caixa, cor: fundo_do_bloco(p), raio: tema::RAIO_CONTROLE as f32 });
                d.pecas.push(Peca::Texto { pos: vec2(folga, y + folga * 0.8), galeria: g, letra: l * 0.82, titulo: false });
                y += caixa.height() + l * 1.0;
            }
            Bloco::Diagrama { lingua, texto } => {
                if matches!(anterior, Some(Bloco::Item { .. })) {
                    y += l * 0.4;
                }
                let rect = Rect::from_min_size(pos2(0.0, y), vec2(largura, altura_do_diagrama(tamanho(lingua, texto), largura)));
                d.diagramas.push(LugarDiagrama { rect, lingua: lingua.clone(), texto: texto.clone() });
                y += rect.height() + l * 1.0;
            }
            Bloco::Tabela { alinhamentos, cabecalho, linhas } => {
                if matches!(anterior, Some(Bloco::Item { .. })) {
                    y += l * 0.4;
                }
                for linha in cabecalho.iter().chain(linhas.iter()) {
                    for celula in linha {
                        d.palavras += palavras(celula);
                    }
                }
                let zt_tabela = l / 14.5;
                y = desenho::compor_tabela(pintor, &mut d.pecas, y, alinhamentos, cabecalho.as_ref(), linhas, t, largura, zt_tabela) + l * 1.0;
            }
            Bloco::Regra => {
                y += l * 0.6;
                d.pecas.push(Peca::Linha { a: pos2(0.0, y), b: pos2(largura, y), cor: p.borda });
                y += l * 1.4;
            }
            Bloco::Vazio => {
                // Depois de uma lista, o espaço de um parágrafo.
                if matches!(anterior, Some(Bloco::Item { .. })) {
                    y += l * 0.5;
                }
            }
        }
        anterior = Some(bloco);
    }
    d.altura = y;
    d
}

fn palavras(trechos: &[markdown::Trecho]) -> usize {
    trechos.iter().map(|t| t.texto.split_whitespace().count()).sum()
}

/// Lê o markdown do texto e monta o documento.
pub fn montar(pintor: &egui::Painter, texto: &str, largura: f32, tamanho: &TamanhoDiagrama) -> Documento {
    compor(pintor, &markdown::ler_documento(texto), paleta(), largura, letra(), tamanho)
}

/// Um arquivo que é só um diagrama (.mmd, .puml, .drawio): o documento com ele.
pub fn montar_diagrama(lingua: &str, texto: &str, largura: f32, tamanho: &TamanhoDiagrama) -> Documento {
    let altura = altura_do_diagrama(tamanho(lingua, texto), largura);
    Documento {
        pecas: Vec::new(),
        altura,
        titulos: Vec::new(),
        diagramas: vec![LugarDiagrama { rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(largura, altura)), lingua: lingua.into(), texto: texto.into() }],
        palavras: 0,
    }
}

/// O tema em que os diagramas são desenhados: o claro quando a leitura é clara.
pub fn tema_dos_diagramas() -> &'static str {
    let f = paleta().fundo;
    if (f.r() as u32 + f.g() as u32 + f.b() as u32) > 3 * 128 { "claro" } else { "escuro" }
}

/// A língua do diagrama pela extensão do arquivo ("" quando não é).
pub fn diagrama_pelo_nome(caminho: &str) -> &'static str {
    let ext = caminho.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "mmd" | "mermaid" => "mermaid",
        "puml" | "plantuml" | "pu" => "plantuml",
        "drawio" | "dio" => "drawio",
        _ => "",
    }
}

/// O que a leitura precisa de quem a mostra: pintar os diagramas no lugar deles.
pub type PintarDiagrama<'a> = dyn FnMut(&mut egui::Ui, usize, Rect) + 'a;

/// Mostra o documento em `corpo`: a coluna centralizada, o índice à direita
/// (quando cabe) e o rodapé. `faixa_corte`: a altura da faixa de "cortado",
/// que quem chama desenha embaixo.
pub fn mostrar(ui: &mut egui::Ui, corpo: Rect, doc: &Documento, id: Id, raio: CornerRadius, faixa_corte: f32, pintar_diagrama: &mut PintarDiagrama) {
    let p = paleta();
    ui.painter().rect_filled(corpo, raio, p.fundo);
    let indice = com_indice(corpo.width()) && doc.titulos.len() >= 2;
    let fim = corpo.bottom() - faixa_corte;
    let texto_area = Rect::from_min_max(corpo.min, pos2(if indice { corpo.right() - LARGURA_INDICE } else { corpo.right() }, fim - ALTURA_RODAPE));
    let largura = largura_do_texto(corpo.width());
    let id_pular = id.with("pular");
    let pular: Option<f32> = ui.ctx().data_mut(|m| m.remove_temp(id_pular));
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(texto_area).layout(egui::Layout::top_down(egui::Align::Min)));
    let mut rolagem = egui::ScrollArea::vertical().id_salt(id).auto_shrink(false);
    if let Some(y) = pular {
        rolagem = rolagem.vertical_scroll_offset(y);
    }
    let saida = rolagem.show(&mut filho, |ui| {
        let topo = MARGEM * 0.8;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), doc.altura + topo + MARGEM), Sense::hover());
        let x = r.left() + ((r.width() - largura) / 2.0).max(MARGEM * 0.5);
        let origem = vec2(x, r.top() + topo);
        desenho::pintar_pecas(ui.painter(), origem, &doc.pecas, p.texto, ui.clip_rect().bottom());
        for (i, dg) in doc.diagramas.iter().enumerate() {
            let rect = dg.rect.translate(origem);
            if rect.intersects(ui.clip_rect()) {
                pintar_diagrama(ui, i, rect);
            }
        }
    });
    let deslocamento = saida.state.offset.y;
    crate::registro::sombra_rolagem(ui.painter(), texto_area, deslocamento);
    // O título em que se está: o último que já passou do topo.
    let atual = doc.titulos.iter().rposition(|t| t.y <= deslocamento + 24.0);
    if indice {
        let lado = Rect::from_min_max(pos2(texto_area.right(), corpo.top()), pos2(corpo.right(), fim));
        ui.painter().vline(lado.left(), lado.y_range(), Stroke::new(1.0, p.borda.gamma_multiply(0.7)));
        let mut y = lado.top() + MARGEM * 0.8;
        let titulo = ui.painter().layout_no_wrap("NESTE ARQUIVO".into(), forte(11.0), p.suave);
        ui.painter().galley(pos2(lado.left() + 18.0, y), titulo, p.suave);
        y += 24.0;
        let menor = doc.titulos.iter().map(|t| t.nivel).min().unwrap_or(1);
        for (i, t) in doc.titulos.iter().enumerate() {
            if t.nivel > menor + 2 || y > lado.bottom() - 28.0 {
                continue;
            }
            let recuo = (t.nivel - menor) as f32 * 12.0;
            let linha = Rect::from_min_size(pos2(lado.left() + 10.0, y), vec2(lado.width() - 20.0, 26.0));
            let r = ui.interact(linha, id.with(("indice", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let escolhido = atual == Some(i);
            if escolhido {
                ui.painter().rect_filled(
                    linha,
                    CornerRadius::same(tema::RAIO_ETIQUETA),
                    misturar(p.superficie_alta, p.destaque, if p.fundo.r() > 128 { 0.26 } else { 0.18 }),
                );
            } else if r.hovered() {
                ui.painter().rect_filled(linha, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
            }
            let cor = if escolhido || r.hovered() { p.texto } else { p.suave };
            let fonte = FontId::proportional(12.5);
            crate::registro::texto_cortado(
                ui.painter(),
                pos2(linha.left() + 8.0 + recuo, linha.center().y),
                &t.texto,
                fonte,
                cor,
                linha.width() - 12.0 - recuo,
            );
            if r.clicked() {
                ui.ctx().data_mut(|m| m.insert_temp(id_pular, (t.y + MARGEM * 0.8 - 12.0).max(0.0)));
                ui.ctx().request_repaint();
            }
            y += 27.0;
        }
    }
    // O rodapé: onde se está, as palavras, o tempo de leitura e os diagramas.
    let rodape = Rect::from_min_max(pos2(corpo.left(), fim - ALTURA_RODAPE), pos2(texto_area.right(), fim));
    ui.painter().hline(rodape.x_range(), rodape.top(), Stroke::new(1.0, p.borda.gamma_multiply(0.7)));
    let mut partes = Vec::new();
    if let Some(t) = atual.and_then(|i| doc.titulos.get(i)) {
        partes.push(t.texto.clone());
    }
    partes.push(format!("{} {}", doc.palavras, if doc.palavras == 1 { "palavra" } else { "palavras" }));
    let minutos = doc.palavras.div_ceil(200).max(1);
    partes.push(format!("{minutos} min de leitura"));
    if !doc.diagramas.is_empty() {
        let n = doc.diagramas.len();
        partes.push(format!("{n} {}", if n == 1 { "diagrama" } else { "diagramas" }));
    }
    crate::registro::texto_cortado(
        ui.painter(),
        pos2(rodape.left() + 16.0, rodape.center().y),
        &partes.join("  ·  "),
        FontId::proportional(11.5),
        p.suave,
        rodape.width() - 32.0,
    );
}

/// O botão "Aa" do cabeçalho, com o menu do tema da leitura, o tamanho da
/// letra e a largura. Devolve se algo mudou (a leitura precisa ser refeita).
pub fn botao_tema(ui: &mut egui::Ui) -> bool {
    let app = tema::cores();
    let pref = preferencia();
    let mut nova = pref;
    let (rect, r) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Tema da leitura");
    let aberto = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    let fundo = if aberto {
        misturar(app.superficie_alta, app.destaque, 0.16)
    } else if r.hovered() {
        app.realce
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(tema::RAIO_CONTROLE),
        fundo,
        Stroke::new(1.0, if aberto { app.destaque.gamma_multiply(0.6) } else { app.borda }),
        StrokeKind::Inside,
    );
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Aa", forte(13.0), app.texto);
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(250.0);
        ui.add_space(2.0);
        ui.label(egui::RichText::new("TEMA DA LEITURA").font(forte(11.0)).color(app.suave));
        ui.add_space(2.0);
        for t in TemaLeitura::TODOS {
            let (linha, rl) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
            let rl = rl.on_hover_cursor(egui::CursorIcon::PointingHand);
            if pref.tema == t {
                ui.painter().rect_filled(linha, CornerRadius::same(tema::RAIO_ETIQUETA), tema::fundo_escolhido());
            } else if rl.hovered() {
                ui.painter().rect_filled(linha, CornerRadius::same(tema::RAIO_ETIQUETA), app.realce);
            }
            let pt = t.paleta();
            let amostra = Rect::from_min_size(pos2(linha.left() + 8.0, linha.center().y - 10.0), vec2(30.0, 20.0));
            ui.painter().rect(amostra, CornerRadius::same(5), pt.fundo, Stroke::new(1.0, app.borda), StrokeKind::Inside);
            ui.painter().text(amostra.center(), Align2::CENTER_CENTER, "Aa", forte(10.0), pt.texto);
            ui.painter().text(pos2(amostra.right() + 10.0, linha.center().y), Align2::LEFT_CENTER, t.nome(), FontId::proportional(13.0), app.texto);
            if pref.tema == t {
                let c = pos2(linha.right() - 16.0, linha.center().y);
                ui.painter().add(egui::Shape::line(vec![c + vec2(-4.5, 0.0), c + vec2(-1.5, 3.0), c + vec2(4.5, -3.5)], Stroke::new(1.6, app.destaque)));
            }
            if rl.clicked() {
                nova.tema = t;
            }
        }
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.label(egui::RichText::new("Tamanho do texto").size(12.5).color(app.suave));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if tema::botao_secundario_com(ui, "A+", pref.letra < LETRA_MAX).on_hover_text("Letra maior").clicked() {
                    nova.letra = pref.letra + 1;
                }
                ui.label(egui::RichText::new(pref.letra.to_string()).size(12.5).color(app.texto));
                if tema::botao_secundario_com(ui, "A−", pref.letra > LETRA_MIN).on_hover_text("Letra menor").clicked() {
                    nova.letra = pref.letra - 1;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.label(egui::RichText::new("Largura").size(12.5).color(app.suave));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(i) = tema::segmentado(ui, &["Estreita", "Larga"], usize::from(pref.larga)) {
                    nova.larga = i == 1;
                }
            });
        });
    });
    if nova != pref {
        mudar(nova);
        true
    } else {
        false
    }
}

/// A chave do cache da leitura: muda quando a largura, as cores ou a letra mudam.
/// `diagramas`: quantos diagramas já chegaram (a altura deles muda a composição).
pub fn chave(largura: f32, diagramas: u64) -> (u32, Color32, u8, bool, u64) {
    let pref = preferencia();
    (largura as u32, paleta().fundo, pref.letra, pref.larga, diagramas)
}

/// Uma composição pronta, guardada junto da chave em que foi feita.
pub type Guardada = ((u32, Color32, u8, bool, u64), Arc<Documento>);

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn preferencia_ida_e_volta() {
        let p = Preferencia::ler("leitura;18;larga");
        assert_eq!(p, Preferencia { tema: TemaLeitura::Sepia, letra: 18, larga: true });
        assert_eq!(p.chave(), "leitura;18;larga");
        assert_eq!(Preferencia::ler(""), Preferencia::PADRAO);
        assert_eq!(Preferencia::ler("roxo;99;meia").letra, LETRA_MAX);
        assert_eq!(Preferencia::ler("roxo;99;meia").tema, TemaLeitura::App);
    }

    #[test]
    fn indice_e_palavras() {
        let ctx = egui::Context::default();
        tema::instalar(&ctx);
        let mut doc = None;
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            let pintor = ui.painter();
            let blocos = markdown::ler_documento("# Fluxo\nUm dois três.\n## Regras\n- quatro cinco\n```mermaid\nflowchart LR\n```");
            doc = Some(compor(pintor, &blocos, &tema::ESCURO, 600.0, 16.0, &|_, _| None));
        });
        saida.textures_delta.clear();
        let doc = doc.unwrap();
        assert_eq!(doc.titulos.iter().map(|t| t.texto.as_str()).collect::<Vec<_>>(), ["Fluxo", "Regras"]);
        assert!(doc.titulos[1].y > doc.titulos[0].y);
        assert_eq!(doc.palavras, 5);
        assert_eq!(doc.diagramas.len(), 1);
        assert_eq!(doc.diagramas[0].lingua, "mermaid");
    }
}
