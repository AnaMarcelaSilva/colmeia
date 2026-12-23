//! Aparência da Colmeia: paletas clara e escura, fontes, estilo dos controles,
//! os componentes de filtro (chip e seletor segmentado) e o fundo em favo.
//!
//! As decisões seguem a seção "Linguagem visual" do documento: poucos tons
//! neutros, separação por claridade em vez de linhas, três tamanhos de canto
//! e uma única cor de destaque.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, TextStyle, Theme,
    ThemePreference, Visuals, pos2, vec2,
};

/// Cantos: etiquetas, controles, cartões, superfícies (colunas, painéis) e
/// janelas. Uma pílula usa metade da altura. As peças novas usam só estes.
/// As alturas dos controles: o botão principal, os botões secundários e os
/// chips (um pouco menores) e as linhas de menu.
pub const ALTURA_BOTAO: f32 = 32.0;
pub const ALTURA_CONTROLE: f32 = 30.0;
pub const ALTURA_MENU: f32 = 30.0;
pub const RAIO_ETIQUETA: u8 = 6;
pub const RAIO_CONTROLE: u8 = 8;
pub const RAIO_CARTAO: u8 = 12;
pub const RAIO_SUPERFICIE: u8 = 12;
pub const RAIO_JANELA: u8 = 12;

pub struct Paleta {
    /// Fundo do conteúdo: o cartão principal e as telas que ocupam a janela.
    pub fundo: Color32,
    /// A janela por trás do cartão (a cor de base do gradiente).
    pub janela: Color32,
    /// A barra lateral quando ela tem fundo próprio.
    pub trilho: Color32,
    /// Colunas do quadro e áreas recuadas.
    pub superficie: Color32,
    /// Cartões, menus e janelas: o que fica "por cima".
    pub superficie_alta: Color32,
    pub realce: Color32,
    pub borda: Color32,
    pub texto: Color32,
    pub suave: Color32,
    pub destaque: Color32,
    pub ok: Color32,
    pub alerta: Color32,
    pub erro: Color32,
    /// A coluna Concluído: um azul, para não se confundir com a Revisão (destaque).
    pub concluido: Color32,
    pub favo: Color32,
    /// Fio de luz de 1 px logo abaixo da borda de cima dos cartões.
    pub luz: Color32,
    /// Os três pontos do gradiente da janela, de baixo à esquerda para cima à direita (35°).
    pub gradiente: [Color32; 3],
    /// O brilho do destaque no canto de baixo à esquerda da janela.
    pub brilho: Color32,
    /// Sombra longa e fraca dos cartões.
    pub sombra: Color32,
    pub marca: CoresMarca,
    /// As cores de etiqueta (roxo, azul, água, âmbar, rosa): o quadrado de
    /// cada workspace no trilho, escolhido pelo nome.
    pub etiquetas: [Color32; 5],
    pub terminal_fundo: Color32,
    pub terminal_texto: Color32,
    pub ansi: [Color32; 16],
}

/// As cores da logo: as asas, o corpo e a cabeça de mel. Um jogo para fundo
/// escuro e outro para claro (as asas trocam de tom com o corpo).
#[derive(Clone, Copy)]
pub struct CoresMarca {
    pub asa: Color32,
    pub corpo: Color32,
    pub mel: Color32,
}

const MARCA_ESCURO: CoresMarca = CoresMarca { asa: rgb(0x5b47bd), corpo: rgb(0x8f72f6), mel: rgb(0xf4b544) };
const MARCA_CLARO: CoresMarca = CoresMarca { asa: rgb(0xae98f6), corpo: rgb(0x6a45e0), mel: rgb(0xeba22a) };

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Cor translúcida (alfa de 0 a 255), pré-multiplicada como o egui guarda.
const fn rgba(v: u32, alfa: u8) -> Color32 {
    let a = alfa as u32;
    let (r, g, b) = ((v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff);
    Color32::from_rgba_premultiplied(((r * a + 127) / 255) as u8, ((g * a + 127) / 255) as u8, ((b * a + 127) / 255) as u8, alfa)
}

/// Escuro: grafite neutro, o violeta só no destaque (decisão de 03/12).
#[rustfmt::skip]
pub const ESCURO: Paleta = Paleta {
    fundo: rgb(0x111113),
    janela: rgb(0x0a0a0b),
    trilho: rgb(0x0d0d0f),
    superficie: rgb(0x17171a),
    superficie_alta: rgb(0x1d1d21),
    realce: rgb(0x26262b),
    borda: rgb(0x2a2a2f),
    texto: rgb(0xededf0),
    suave: rgb(0x9b9ba4),
    destaque: rgb(0xae8ff7),
    ok: rgb(0x6fd49b),
    alerta: rgb(0xf1b65f),
    erro: rgb(0xf4707c),
    concluido: rgb(0x72b7f5),
    favo: Color32::from_rgba_premultiplied(24, 24, 24, 24),
    luz: rgba(0xffffff, 10),
    gradiente: [rgb(0x17122a), rgb(0x0c0c0e), rgb(0x0a0a0b)],
    brilho: rgba(0xae8ff7, 40),
    sombra: rgba(0x000000, 110),
    marca: MARCA_ESCURO,
    etiquetas: [rgb(0xae8ff7), rgb(0x6ea8fe), rgb(0x5fd0c9), rgb(0xf1b65f), rgb(0xf08bbd)],
    terminal_fundo: rgb(0x0e0e10),
    terminal_texto: rgb(0xdcdce2),
    ansi: [
        rgb(0x1c1c20), rgb(0xf2616f), rgb(0x7fd18b), rgb(0xf2c46b), rgb(0x6aa7f8), rgb(0xc792ea), rgb(0x5fd7e6), rgb(0xd7d7dd),
        rgb(0x5d5d66), rgb(0xff7b86), rgb(0x9be3a5), rgb(0xffd98a), rgb(0x8cbcff), rgb(0xdcb0f5), rgb(0x86e6f0), rgb(0xffffff),
    ],
};

/// Claro: o mesmo desenho do escuro em neutro claro (03/12). Cartões brancos
/// sobre um cinza quase branco, borda fina e o violeta só no destaque.
#[rustfmt::skip]
pub const CLARO: Paleta = Paleta {
    // Em camadas, como o escuro: a janela e o trilho num cinza que se vê, o
    // conteúdo um pouco mais claro e o que fica por cima (cartões, terminal,
    // menus) em branco, com borda firme (04/12: o claro estava apagado).
    fundo: rgb(0xf7f7f9),
    janela: rgb(0xe3e3e9),
    trilho: rgb(0xe3e3e9),
    superficie: rgb(0xfdfdfe),
    superficie_alta: rgb(0xffffff),
    realce: rgb(0xe7e7ee),
    borda: rgb(0xd3d3dc),
    texto: rgb(0x111115),
    suave: rgb(0x50505c),
    destaque: rgb(0x6a43d4),
    ok: rgb(0x11713f),
    alerta: rgb(0xa84d08),
    erro: rgb(0xc0283f),
    concluido: rgb(0x1d5fb4),
    favo: Color32::from_rgba_premultiplied(0, 0, 0, 20),
    luz: rgba(0xffffff, 230),
    gradiente: [rgb(0xdcd3f4), rgb(0xe5e5ea), rgb(0xe3e3e9)],
    brilho: rgba(0x6a43d4, 30),
    sombra: rgba(0x18181f, 26),
    marca: MARCA_CLARO,
    etiquetas: [rgb(0x6a43d4), rgb(0x2e6bd6), rgb(0x0f7c78), rgb(0xa84d08), rgb(0xb8327a)],
    terminal_fundo: rgb(0xffffff),
    terminal_texto: rgb(0x16161b),
    ansi: [
        rgb(0x1b1f27), rgb(0xbe2236), rgb(0x16793f), rgb(0x855a00), rgb(0x1f58bd), rgb(0x7a33c4), rgb(0x0b6e7e), rgb(0x4d5360),
        rgb(0x5a6272), rgb(0xc72f43), rgb(0x1a8049), rgb(0x8f6400), rgb(0x2a65cf), rgb(0x8746d1), rgb(0x0d7a8b), rgb(0x1b1f27),
    ],
};

/// Tema leitura: tons quentes de papel, contraste suave para ler por muito tempo.
/// O destaque é ameixa: quente, mas longe do âmbar do alerta e do vermelho do erro.
#[rustfmt::skip]
pub const LEITURA: Paleta = Paleta {
    fundo: rgb(0xfaf5ea),
    janela: rgb(0xede3cf),
    trilho: rgb(0xe6dac1),
    superficie: rgb(0xf3ebda),
    superficie_alta: rgb(0xfffcf4),
    realce: rgb(0xe8dcc2),
    borda: rgb(0xd8c9a8),
    texto: rgb(0x36291e),
    suave: rgb(0x6a5b4a),
    destaque: rgb(0x7a4486),
    ok: rgb(0x3f6829),
    alerta: rgb(0x7a5c00),
    erro: rgb(0xad3429),
    concluido: rgb(0x2f5c8a),
    favo: Color32::from_rgba_premultiplied(0, 0, 0, 22),
    luz: rgba(0xffffff, 179),
    gradiente: [rgb(0xe6d6cf), rgb(0xebe0cc), rgb(0xefe6d3)],
    brilho: rgba(0x7a4486, 26),
    sombra: rgba(0x503714, 25),
    marca: MARCA_CLARO,
    etiquetas: [rgb(0x7a4486), rgb(0x3b5e8c), rgb(0x2f7470), rgb(0x7a5c00), rgb(0xa3405f)],
    terminal_fundo: rgb(0xf6efe0),
    terminal_texto: rgb(0x36291e),
    ansi: [
        rgb(0x3a2f24), rgb(0xb3372d), rgb(0x4d7a36), rgb(0x8a6410), rgb(0x3b5e8c), rgb(0x86457a), rgb(0x2f7470), rgb(0x77695a),
        rgb(0x8a7c6a), rgb(0xc7473c), rgb(0x5e8f45), rgb(0xa07418), rgb(0x4a70a3), rgb(0x9a568d), rgb(0x3a8781), rgb(0x3a2f24),
    ],
};

/// Tema fosco: carvão morno sem brilho, contraste mais baixo que o escuro e
/// cores de estado apagadas, para uma tela que não chama atenção.
#[rustfmt::skip]
pub const FOSCO: Paleta = Paleta {
    fundo: rgb(0x1a1a1f),
    janela: rgb(0x131316),
    trilho: rgb(0x16161a),
    superficie: rgb(0x25252b),
    superficie_alta: rgb(0x2d2d34),
    realce: rgb(0x37373f),
    borda: rgb(0x40404a),
    texto: rgb(0xe2e0da),
    suave: rgb(0xaaa8a1),
    destaque: rgb(0xab9ad9),
    ok: rgb(0x93c29b),
    alerta: rgb(0xd8b277),
    erro: rgb(0xdc8e95),
    concluido: rgb(0x8fb9e6),
    favo: Color32::from_rgba_premultiplied(18, 18, 18, 18),
    luz: rgba(0xffffff, 10),
    gradiente: [rgb(0x221e2c), rgb(0x151518), rgb(0x131316)],
    brilho: rgba(0xab9ad9, 36),
    sombra: rgba(0x000000, 80),
    marca: MARCA_ESCURO,
    etiquetas: [rgb(0xab9ad9), rgb(0x8eaedb), rgb(0x88c3c0), rgb(0xd8b277), rgb(0xd79bbb)],
    terminal_fundo: rgb(0x1c1c20),
    terminal_texto: rgb(0xd0cec7),
    ansi: [
        rgb(0x2a2b2e), rgb(0xd1848a), rgb(0x8db992), rgb(0xd2bb7a), rgb(0x8aa6cf), rgb(0xb39ccc), rgb(0x86bcc3), rgb(0xcdcbc5),
        rgb(0x6c6b67), rgb(0xe09aa0), rgb(0xa5cda9), rgb(0xe0cb90), rgb(0xa3bcdd), rgb(0xc7b3dc), rgb(0xa0d0d6), rgb(0xe8e6e0),
    ],
};

/// Mistura opaca de `a` para `b` (t = 0 dá `a`, t = 1 dá `b`). Para fundos
/// tingidos: uma cor translúcida sobre um painel sem nada embaixo se mistura
/// com o preto da janela, não com o fundo do tema.
pub fn misturar(a: Color32, b: Color32, t: f32) -> Color32 {
    let canal = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(canal(a.r(), b.r()), canal(a.g(), b.g()), canal(a.b(), b.b()))
}

/// Fundo de faixa tingido pela cor do aviso, já opaco sobre o fundo do tema.
pub fn fundo_tingido(p: &Paleta, cor: Color32, claro: bool) -> Color32 {
    misturar(p.fundo, cor, if claro { 0.12 } else { 0.18 })
}

/// 0 = escuro, 1 = claro, 2 = leitura, 3 = fosco.
static ATUAL: AtomicU8 = AtomicU8::new(0);

/// As cores do tema que está na tela agora.
pub fn cores() -> &'static Paleta {
    match ATUAL.load(Ordering::Relaxed) {
        1 => &CLARO,
        2 => &LEITURA,
        3 => &FOSCO,
        _ => &ESCURO,
    }
}

/// Luminância relativa (WCAG) de uma cor opaca.
fn luminancia(c: Color32) -> f32 {
    let canal = |v: u8| {
        let x = v as f32 / 255.0;
        if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * canal(c.r()) + 0.7152 * canal(c.g()) + 0.0722 * canal(c.b())
}

/// Contraste (WCAG, de 1 a 21) entre duas cores opacas.
pub fn contraste(a: Color32, b: Color32) -> f32 {
    let (x, y) = (luminancia(a), luminancia(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A cor, puxada para a cor do texto até ter o contraste pedido sobre o
/// fundo: um programa que escolhe as próprias cores para um fundo escuro
/// (o Claude Code no tema dele) continua legível no tema claro, no mesmo tom.
pub fn legivel(cor: Color32, fundo: Color32, texto: Color32, minimo: f32) -> Color32 {
    let cor = Color32::from_rgb(cor.r(), cor.g(), cor.b());
    if contraste(cor, fundo) >= minimo {
        return cor;
    }
    let mut t = 0.15;
    while t < 1.0 {
        let c = misturar(cor, texto, t);
        if contraste(c, fundo) >= minimo {
            return c;
        }
        t += 0.15;
    }
    texto
}

/// O tema que está na tela agora.
pub fn escolha_atual() -> Escolha {
    match ATUAL.load(Ordering::Relaxed) {
        1 => Escolha::Claro,
        2 => Escolha::Leitura,
        3 => Escolha::Fosco,
        _ => Escolha::Escuro,
    }
}

/// Tema de fundo claro (claro ou leitura).
pub fn claro() -> bool {
    matches!(ATUAL.load(Ordering::Relaxed), 1 | 2)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Escolha {
    Escuro,
    Fosco,
    Claro,
    Leitura,
}

impl Escolha {
    pub const TODAS: [Escolha; 4] = [Escolha::Escuro, Escolha::Fosco, Escolha::Claro, Escolha::Leitura];

    pub fn nome(self) -> &'static str {
        match self {
            Escolha::Escuro => "Escuro",
            Escolha::Fosco => "Fosco",
            Escolha::Claro => "Claro",
            Escolha::Leitura => "Leitura",
        }
    }

    /// Nome gravado no perfil pelo núcleo.
    pub fn chave(self) -> &'static str {
        match self {
            Escolha::Escuro => "escuro",
            Escolha::Fosco => "fosco",
            Escolha::Claro => "claro",
            Escolha::Leitura => "leitura",
        }
    }

    /// Tema de fundo escuro (escuro ou fosco).
    pub fn escuro(self) -> bool {
        matches!(self, Escolha::Escuro | Escolha::Fosco)
    }

    pub fn da_chave(chave: &str) -> Escolha {
        Escolha::TODAS.into_iter().find(|e| e.chave() == chave).unwrap_or(Escolha::Escuro)
    }

    /// O egui só tem os temas escuro e claro; o fosco usa a vaga do escuro e o
    /// de leitura a do claro, cada um com as próprias cores.
    pub fn aplicar(self, ctx: &egui::Context) {
        match self {
            Escolha::Escuro => {
                ATUAL.store(0, Ordering::Relaxed);
                ctx.set_visuals_of(Theme::Dark, visuais(&ESCURO, Visuals::dark()));
                ctx.set_theme(ThemePreference::Dark);
            }
            Escolha::Fosco => {
                ATUAL.store(3, Ordering::Relaxed);
                ctx.set_visuals_of(Theme::Dark, visuais(&FOSCO, Visuals::dark()));
                ctx.set_theme(ThemePreference::Dark);
            }
            Escolha::Claro => {
                ATUAL.store(1, Ordering::Relaxed);
                ctx.set_visuals_of(Theme::Light, visuais(&CLARO, Visuals::light()));
                ctx.set_theme(ThemePreference::Light);
            }
            Escolha::Leitura => {
                ATUAL.store(2, Ordering::Relaxed);
                ctx.set_visuals_of(Theme::Light, visuais(&LEITURA, Visuals::light()));
                ctx.set_theme(ThemePreference::Light);
            }
        }
    }
}

/// Fonte do texto em peso seminegrito (títulos, nomes, valores).
pub fn forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("forte".into()))
}

pub fn texto_forte(texto: impl Into<String>, tamanho: f32) -> RichText {
    RichText::new(texto).font(forte(tamanho))
}

pub fn instalar(ctx: &egui::Context) {
    let mut fontes = FontDefinitions::default();
    let mut adicionar = |nome: &str, dados: &'static [u8]| {
        fontes.font_data.insert(nome.to_owned(), Arc::new(FontData::from_static(dados)));
    };
    adicionar("inter", include_bytes!("../fontes/Inter-Regular.ttf"));
    adicionar("inter-forte", include_bytes!("../fontes/Inter-SemiBold.ttf"));
    adicionar("jetbrains", include_bytes!("../fontes/JetBrainsMono-Regular.ttf"));
    // As fontes padrão do egui ficam de reserva para símbolos que a Inter não tem.
    fontes.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".to_owned());
    fontes.families.entry(FontFamily::Monospace).or_default().insert(0, "jetbrains".to_owned());
    let reserva = fontes.families[&FontFamily::Proportional].clone();
    fontes.families.insert(FontFamily::Name("forte".into()), std::iter::once("inter-forte".to_owned()).chain(reserva).collect());
    ctx.set_fonts(fontes);

    ctx.set_visuals_of(Theme::Dark, visuais(&ESCURO, Visuals::dark()));
    ctx.set_visuals_of(Theme::Light, visuais(&CLARO, Visuals::light()));
    // Nos dois estilos (escuro e claro): o fosco usa a vaga do escuro, o claro
    // e o leitura a do claro e, sem isto, ficariam com os tamanhos e
    // espaçamentos padrão do egui.
    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.menu_spacing = 4.0;
        let tamanhos = [
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
            (TextStyle::Heading, forte(17.0)),
        ];
        s.text_styles = tamanhos.into_iter().collect();
    });
}

fn visuais(p: &Paleta, mut v: Visuals) -> Visuals {
    let raio = CornerRadius::same(RAIO_CONTROLE);
    v.panel_fill = p.fundo;
    v.window_fill = p.superficie_alta;
    v.window_stroke = Stroke::new(1.0, p.borda);
    v.window_corner_radius = CornerRadius::same(RAIO_SUPERFICIE);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = p.superficie;
    v.faint_bg_color = p.superficie;
    v.override_text_color = Some(p.texto);
    v.selection.bg_fill = p.destaque.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.destaque);
    v.hyperlink_color = p.destaque;
    // Cursor de texto fixo: o piscar redesenha a janela duas vezes por
    // segundo enquanto um campo tem o foco (a caixa de mensagem tem quase
    // sempre), e a tela parada deixa de ficar parada.
    v.text_cursor.blink = false;
    let w = &mut v.widgets;
    for (estado, fundo, borda) in [
        (&mut w.inactive, p.superficie_alta, p.borda),
        (&mut w.hovered, p.realce, p.borda),
        (&mut w.active, p.realce, p.destaque),
        (&mut w.open, p.realce, p.borda),
    ] {
        estado.bg_fill = fundo;
        estado.weak_bg_fill = fundo;
        estado.bg_stroke = Stroke::new(1.0, borda);
        estado.fg_stroke = Stroke::new(1.0, p.texto);
        estado.corner_radius = raio;
        estado.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.borda);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.texto);
    w.noninteractive.corner_radius = raio;
    v
}

/// Logo (três células): duas asas e o corpo encaixados na grade do favo, com
/// a cabeça de mel; a abelha vista de cima. A geometria é a da grade de 64 do
/// desenho original e ocupa um quadro de `raio` × 2,3 de lado. Até 24 px entra
/// a versão pequena (células menores e cabeça maior, para ler em 16 px).
pub fn logo(pintor: &egui::Painter, centro: Pos2, raio: f32) {
    let m = cores().marca;
    let escala = raio * 2.3 / 64.0;
    let pequena = raio * 2.3 <= 24.0;
    let (celula, y_mel, mel, canto) = if pequena { (11.4, 9.2, 5.4, 1.0) } else { (12.0, 9.6, 4.6, 1.2) };
    let dx = 3.0_f32.sqrt() * 14.0 / 2.0;
    // O desenho vai de y 5 a 61 na grade: o meio é 33.
    let ponto = |x: f32, y: f32| centro + vec2(x - 32.0, y - 33.0) * escala;
    for (x, y, r, cor) in [(32.0 - dx, 28.0, celula, m.asa), (32.0 + dx, 28.0, celula, m.asa), (32.0, 49.0, celula, m.corpo), (32.0, y_mel, mel, m.mel)] {
        let pontos = mascote::arredondar(&mascote::hexagono(ponto(x, y), r * escala, false), canto * escala);
        pintor.add(Shape::convex_polygon(pontos, cor, Stroke::NONE));
    }
}

/// Duração das transições de cor (mouse em cima, escolhido).
pub const TRANSICAO: f32 = 0.15;

/// Quanto do estado "ligado" já entrou, de 0 a 1, em `TRANSICAO`. O egui só
/// pede quadros enquanto a transição anda: parada, a tela não redesenha.
pub fn transicao(ui: &egui::Ui, id: egui::Id, ligado: bool) -> f32 {
    ui.ctx().animate_bool_with_time(id, ligado, TRANSICAO)
}

/// A cor que vai de `parada` a `ligada` com a transição (cores translúcidas também).
pub fn cor_animada(ui: &egui::Ui, id: egui::Id, ligado: bool, parada: Color32, ligada: Color32) -> Color32 {
    parada.lerp_to_gamma(ligada, transicao(ui, id, ligado))
}

/// Seta para baixo desenhada, sem depender de a fonte ter o símbolo.
fn seta(pintor: &egui::Painter, centro: Pos2, cor: Color32) {
    let pontos = vec![centro + vec2(-3.5, -1.5), centro + vec2(3.5, -1.5), centro + vec2(0.0, 2.5)];
    pintor.add(Shape::convex_polygon(pontos, cor, Stroke::NONE));
}

/// Filtro em forma de chip arredondado: "Rótulo: valor ▾". Destacado quando o
/// filtro está em uso, para ficar claro que a lista está filtrada.
pub fn chip(ui: &mut egui::Ui, rotulo: &str, valor: &str, em_uso: bool) -> Response {
    chip_com_largura(ui, rotulo, valor, em_uso, f32::INFINITY)
}

/// A largura do chip sem corte (para reservar o espaço antes de desenhar).
pub fn largura_chip(ui: &egui::Ui, rotulo: &str, valor: &str) -> f32 {
    let p = cores();
    let fonte = FontId::proportional(13.0);
    let rotulo = if valor.is_empty() { rotulo.to_owned() } else { format!("{rotulo}: ") };
    let r = ui.painter().layout_no_wrap(rotulo, fonte, p.suave).size().x;
    let v = ui.painter().layout_no_wrap(valor.to_owned(), forte(13.0), p.texto).size().x;
    12.0 + r + v + 8.0 + 7.0 + 12.0
}

/// O chip em até `maximo` de largura: o valor se corta com "…" (quem chama
/// põe o valor inteiro na dica); o rótulo e a seta nunca.
pub fn chip_com_largura(ui: &mut egui::Ui, rotulo: &str, valor: &str, em_uso: bool, maximo: f32) -> Response {
    let p = cores();
    let fonte = FontId::proportional(13.0);
    // Sem valor, o chip vira um botão de menu: só o rótulo, na cor do texto.
    let (rotulo, cor_rotulo) = if valor.is_empty() { (rotulo.to_owned(), p.texto) } else { (format!("{rotulo}: "), p.suave) };
    let texto_rotulo = ui.painter().layout_no_wrap(rotulo, fonte.clone(), cor_rotulo);
    let cor_valor = if em_uso { p.destaque } else { p.texto };
    // Respiro: 14 antes do texto, 10 entre o texto e a seta, 14 depois da seta.
    let fixo = 12.0 + texto_rotulo.size().x + 8.0 + 7.0 + 12.0;
    let texto_valor = cortar(ui.painter(), valor, egui::TextFormat::simple(forte(13.0), cor_valor), (maximo - fixo).max(24.0), 1, true);
    let largura = fixo + texto_valor.size().x;
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, ALTURA_CONTROLE), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    let tingido = misturar(p.superficie_alta, p.destaque, if claro() { 0.12 } else { 0.18 });
    let fundo = cor_animada(ui, resposta.id.with("mouse"), resposta.hovered(), p.superficie_alta, p.realce);
    let uso = transicao(ui, resposta.id.with("uso"), em_uso);
    let fundo = fundo.lerp_to_gamma(tingido, uso);
    let borda = p.borda.lerp_to_gamma(misturar(p.superficie_alta, p.destaque, 0.6), uso);
    let pintor = ui.painter();
    pintor.rect(rect, CornerRadius::same(RAIO_CONTROLE), fundo, Stroke::new(1.0, borda), egui::StrokeKind::Inside);
    let y = rect.center().y;
    let x = rect.left() + 12.0;
    pintor.galley(pos2(x, y - texto_rotulo.size().y / 2.0), texto_rotulo.clone(), cor_rotulo);
    pintor.galley(pos2(x + texto_rotulo.size().x, y - texto_valor.size().y / 2.0), texto_valor, p.texto);
    seta(pintor, pos2(rect.right() - 15.5, y + 0.5), if em_uso { p.destaque } else { p.suave });
    resposta
}

/// Seletor segmentado: várias opções numa pílula só, a escolhida preenchida.
/// `show_rows` com as linhas coladas (sem espaço entre elas). O egui acha as
/// linhas visíveis com o espaçamento do `ui` de fora; zerado só dentro, a
/// conta usa o espaço de sempre e as últimas linhas da área ficam de fora.
pub fn linhas_coladas<R>(
    ui: &mut egui::Ui,
    rolagem: egui::ScrollArea,
    altura: f32,
    total: usize,
    conteudo: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let antes = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let saida = rolagem.show_rows(ui, altura, total, conteudo);
    ui.spacing_mut().item_spacing.y = antes;
    saida
}

/// Retorna o índice clicado, se houver.
pub fn segmentado(ui: &mut egui::Ui, opcoes: &[&str], escolhida: usize) -> Option<usize> {
    segmentado_com_largura(ui, opcoes, escolhida, None)
}

/// Igual ao `segmentado`, mas ocupando exatamente `largura` (partes iguais):
/// usado onde o espaço é fixo, como a barra lateral.
pub fn segmentado_com_largura(ui: &mut egui::Ui, opcoes: &[&str], escolhida: usize, largura: Option<f32>) -> Option<usize> {
    let p = cores();
    let fonte = FontId::proportional(13.0);
    let larguras: Vec<f32> = match largura {
        Some(total) => vec![(total - 8.0) / opcoes.len() as f32; opcoes.len()],
        None => opcoes.iter().map(|o| ui.painter().layout_no_wrap((*o).to_owned(), fonte.clone(), p.texto).size().x + 30.0).collect(),
    };
    let (rect, _) = ui.allocate_exact_size(vec2(larguras.iter().sum::<f32>() + 6.0, ALTURA_CONTROLE), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(RAIO_CONTROLE), p.superficie, Stroke::new(1.0, p.borda.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    let mut partes = Vec::with_capacity(opcoes.len());
    let mut x = rect.left() + 3.0;
    for largura in &larguras {
        partes.push(Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*largura, rect.height() - 6.0)));
        x += largura;
    }
    let id = ui.id().with(("segmentado", opcoes[0]));
    // A pílula da escolhida desliza até a nova escolha.
    let posicao = ui.ctx().animate_value_with_time(id.with("pilula"), escolhida as f32, TRANSICAO);
    let (de, para) = (posicao.floor() as usize, (posicao.ceil() as usize).min(partes.len().saturating_sub(1)));
    if let (Some(a), Some(b)) = (partes.get(de), partes.get(para)) {
        let t = posicao - de as f32;
        let pilula = Rect::from_min_max(a.min.lerp(b.min, t), a.max.lerp(b.max, t));
        ui.painter().rect(pilula, CornerRadius::same(RAIO_ETIQUETA), p.superficie_alta, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
    }
    let mut clicada = None;
    for (i, (opcao, parte)) in opcoes.iter().zip(&partes).enumerate() {
        let resposta = ui.interact(*parte, id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let mouse = transicao(ui, resposta.id.with("mouse"), resposta.hovered() && i != escolhida);
        if mouse > 0.0 {
            ui.painter().rect_filled(*parte, CornerRadius::same(RAIO_ETIQUETA), p.realce.gamma_multiply(mouse));
        }
        let cor = cor_animada(ui, resposta.id.with("cor"), i == escolhida, p.suave, p.texto);
        let fonte = if i == escolhida { forte(13.0) } else { fonte.clone() };
        ui.painter().text(parte.center(), egui::Align2::CENTER_CENTER, *opcao, fonte, cor);
        if resposta.clicked() {
            clicada = Some(i);
        }
    }
    clicada
}

/// Uma aba do topo: ícone, nome e, se houver, um número (em âmbar quando
/// espera você).
pub struct Aba<'a> {
    pub icone: Icone,
    pub nome: &'a str,
    pub numero: Option<(usize, bool)>,
    /// Um ponto no canto do nome: novidade desde a última visita (destaque)
    /// ou algo aberto (verde).
    pub ponto: Option<Color32>,
}

/// Abas sublinhadas: o sublinhado desliza até a escolhida (só durante a
/// transição o egui pede quadros). Uma linha de 1 px corre por baixo de
/// `ate_x`. Retorna a aba clicada.
pub fn abas(ui: &mut egui::Ui, abas: &[Aba], escolhida: usize, ate_x: f32) -> Option<usize> {
    let p = cores();
    let medidas: Vec<(Arc<egui::Galley>, Option<Arc<egui::Galley>>)> = abas
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let fonte = if i == escolhida { forte(13.5) } else { FontId::proportional(13.5) };
            let nome = ui.painter().layout_no_wrap(a.nome.to_owned(), fonte, p.texto);
            let numero = a.numero.map(|(n, _)| ui.painter().layout_no_wrap(n.to_string(), forte(11.0), p.texto));
            (nome, numero)
        })
        .collect();
    let larguras: Vec<f32> = medidas
        .iter()
        .zip(abas)
        .map(|((n, c), a)| {
            28.0 + 16.0 + 7.0 + n.size().x + c.as_ref().map_or(0.0, |c| 7.0 + c.size().x.max(6.0) + 12.0) + if a.ponto.is_some() { 9.0 } else { 0.0 }
        })
        .collect();
    // Um seletor só: a caixa com todas as abas e a pílula da escolhida, que
    // desliza de uma para outra. `ate_x` ficou da linha antiga de baixo.
    let _ = ate_x;
    let (fora, _) = ui.allocate_exact_size(vec2(larguras.iter().sum::<f32>() + 6.0, 40.0), Sense::hover());
    let caixa = Rect::from_min_size(pos2(fora.left(), fora.center().y - 18.0), vec2(fora.width(), 36.0));
    ui.painter().rect(
        caixa,
        CornerRadius::same(RAIO_CONTROLE + 2),
        p.superficie,
        Stroke::new(1.0, misturar(p.borda, p.superficie, 0.3)),
        egui::StrokeKind::Inside,
    );
    let rect = caixa.shrink(3.0);
    let id = ui.id().with(("abas", abas[0].nome));
    let partes: Vec<Rect> = larguras
        .iter()
        .scan(rect.left(), |x, l| {
            let r = Rect::from_min_size(pos2(*x, rect.top()), vec2(*l, rect.height()));
            *x += l;
            Some(r)
        })
        .collect();
    if let Some(alvo) = partes.get(escolhida) {
        let esquerda = ui.ctx().animate_value_with_time(id.with("esquerda"), alvo.left() - rect.left(), 0.22);
        let largura = ui.ctx().animate_value_with_time(id.with("largura"), alvo.width(), 0.22);
        let pilula = Rect::from_min_size(pos2(rect.left() + esquerda, rect.top()), vec2(largura, rect.height()));
        ui.painter().rect_filled(pilula, CornerRadius::same(RAIO_CONTROLE), p.realce);
    }
    let mut clicada = None;
    for (i, ((aba, (nome, numero)), parte)) in abas.iter().zip(medidas).zip(partes.iter().copied()).enumerate() {
        let resposta = ui.interact(parte, id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let ativa = i == escolhida;
        let cor = cor_animada(ui, resposta.id.with("cor"), ativa || resposta.hovered(), p.suave, p.texto);
        let cor_icone = if ativa { p.destaque } else { cor };
        let meio = parte.center().y;
        let mut cx = parte.left() + 14.0;
        desenhar_icone(ui.painter(), pos2(cx + 8.0, meio), aba.icone, cor_icone);
        cx += 16.0 + 7.0;
        ui.painter().galley(pos2(cx, meio - nome.size().y / 2.0), nome.clone(), cor);
        cx += nome.size().x;
        let mut fim = cx;
        if let (Some(numero), Some((_, alerta))) = (numero, aba.numero) {
            let (fundo, texto) = match (alerta, ativa) {
                (true, _) => (p.alerta.gamma_multiply(0.2), p.alerta),
                (false, true) => (p.destaque.gamma_multiply(0.18), p.destaque),
                (false, false) => (p.realce, p.suave),
            };
            let pilula = Rect::from_min_size(pos2(cx + 7.0, meio - 9.0), vec2(numero.size().x.max(6.0) + 12.0, 18.0));
            ui.painter().rect_filled(pilula, CornerRadius::same(9), fundo);
            ui.painter().galley(pilula.center() - numero.size() / 2.0, numero, texto);
            fim = pilula.right();
        }
        if let Some(cor) = aba.ponto {
            ui.painter().circle_filled(pos2(fim + 6.0, meio - 5.0), 3.0, cor);
        }
        if resposta.clicked() && !ativa {
            clicada = Some(i);
        }
    }
    clicada
}

/// O tipo da tarefa pelo prefixo da branch (sem gravar nada): o texto da
/// etiqueta e a cor de etiqueta da paleta. Outro prefixo fica sem tipo.
pub fn tipo_da_branch(branch: &str) -> Option<(&'static str, Color32)> {
    let p = cores();
    let prefixo = branch.split('/').next().unwrap_or_default();
    match prefixo.to_ascii_lowercase().as_str() {
        "feature" | "feat" => Some(("funcionalidade", p.etiquetas[1])),
        "hotfix" | "fix" | "bugfix" => Some(("correção", p.etiquetas[4])),
        "docs" | "doc" => Some(("docs", p.etiquetas[2])),
        "main" | "master" => Some(("main", p.etiquetas[0])),
        // O prefixo que a própria Colmeia sugere ao criar a tarefa.
        "tarefa" | "task" => Some(("tarefa", p.etiquetas[3])),
        _ => None,
    }
}

/// O `realce` que entra e sai com o mouse (itens de menu e de lista).
pub fn fundo_ao_passar(ui: &egui::Ui, resposta: &Response, rect: Rect, raio: u8, ativo: bool) {
    let t = transicao(ui, resposta.id.with("mouse"), ativo && resposta.hovered());
    if t > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::same(raio), cores().realce.gamma_multiply(t));
    }
}

/// Item de menu com respiro nas laterais, fundo ao passar o mouse e marca na
/// opção escolhida. Retorna se foi clicado.
pub fn opcao_menu(ui: &mut egui::Ui, texto: &str, marcada: bool) -> bool {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), p.texto);
    // A largura mínima do menu (set_min_width) manda; ocupar o disponível faria um
    // menu de contexto tomar a tela inteira.
    let largura = (galeria.size().x + 52.0).max(ui.min_rect().width());
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, ALTURA_MENU), Sense::click());
    fundo_ao_passar(ui, &resposta, rect, RAIO_ETIQUETA, true);
    ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
    marca_de_menu(ui.painter(), rect, marcada);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A marca da opção escolhida num menu: o check em destaque, à direita.
pub fn marca_de_menu(pintor: &egui::Painter, rect: Rect, marcada: bool) {
    if marcada {
        desenhar_icone(pintor, pos2(rect.right() - 16.0, rect.center().y), Icone::Check, cores().destaque);
    }
}

/// Item de menu numa árvore (o menu "Ver": o perfil, os workspaces e os
/// projetos de cada um): o `opcao_menu` com recuo por nível e um detalhe
/// suave depois do texto ("· 2 projetos").
pub fn opcao_menu_arvore(ui: &mut egui::Ui, texto: &str, detalhe: Option<&str>, nivel: u8, marcada: bool) -> bool {
    let p = cores();
    // O nível 0 (o workspace) é um cabeçalho: seminegrito; os projetos, texto normal.
    let fonte = if nivel == 0 { forte(13.0) } else { FontId::proportional(13.0) };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), fonte, p.texto);
    let detalhe = detalhe.map(|d| ui.painter().layout_no_wrap(d.to_owned(), FontId::proportional(11.5), p.suave));
    let recuo = 16.0 * nivel as f32;
    let largura = (galeria.size().x + detalhe.as_ref().map_or(0.0, |d| d.size().x + 6.0) + recuo + 52.0).max(ui.min_rect().width());
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, ALTURA_MENU), Sense::click());
    fundo_ao_passar(ui, &resposta, rect, RAIO_ETIQUETA, true);
    let x = rect.left() + 12.0 + recuo;
    let largura_texto = galeria.size().x;
    ui.painter().galley(pos2(x, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
    if let Some(d) = detalhe {
        ui.painter().galley(pos2(x + largura_texto + 6.0, rect.center().y - d.size().y / 2.0), d, p.suave);
    }
    marca_de_menu(ui.painter(), rect, marcada);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Link dentro de uma linha de texto: ocupa só a altura do texto (a linha não
/// cresce por causa dele) e a área de clique passa um pouco acima e abaixo.
pub fn link_em_linha(ui: &mut egui::Ui, texto: &str) -> Response {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.5), p.destaque);
    let (rect, _) = ui.allocate_exact_size(vec2(galeria.size().x + 8.0, galeria.size().y), Sense::hover());
    let resposta = ui.interact(rect.expand2(vec2(0.0, 5.0)), ui.id().with(("link-em-linha", texto)), Sense::click());
    let pos = pos2(rect.left() + 4.0, rect.top());
    let base = pos.y + galeria.size().y;
    let largura = galeria.size().x;
    ui.painter().galley(pos, galeria, p.destaque);
    if resposta.hovered() {
        ui.painter().line_segment([pos2(pos.x, base + 1.0), pos2(pos.x + largura, base + 1.0)], Stroke::new(1.0, p.destaque));
    }
    if resposta.has_focus() {
        ui.painter().rect_stroke(rect.expand2(vec2(0.0, 3.0)), CornerRadius::same(RAIO_ETIQUETA), Stroke::new(1.5, p.destaque), egui::StrokeKind::Inside);
    }
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Link: texto clicável em `destaque`, sem moldura. Com o mouse em cima,
/// sublinhado (nunca fundo de realce, que tira o contraste nos temas claros);
/// com o foco do teclado, o contorno de foco. Inativo, fica suave e sem clique.
pub fn link_com(ui: &mut egui::Ui, texto: &str, ativo: bool) -> Response {
    let p = cores();
    link_na_cor(ui, texto, if ativo { p.destaque } else { p.suave }, ativo)
}

/// Um link que encerra algo ("Excluir tarefa…"): vermelho, longe dos botões.
pub fn link_perigo(ui: &mut egui::Ui, texto: &str) -> Response {
    link_na_cor(ui, texto, cores().erro, true)
}

fn link_na_cor(ui: &mut egui::Ui, texto: &str, cor: Color32, ativo: bool) -> Response {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.5), cor);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 8.0, 24.0), if ativo { Sense::click() } else { Sense::hover() });
    resposta.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, ativo, texto));
    let pos = pos2(rect.left() + 4.0, rect.center().y - galeria.size().y / 2.0);
    let base = pos.y + galeria.size().y;
    let largura = galeria.size().x;
    ui.painter().galley(pos, galeria, cor);
    if ativo && resposta.hovered() {
        ui.painter().line_segment([pos2(pos.x, base + 1.0), pos2(pos.x + largura, base + 1.0)], Stroke::new(1.0, cor));
    }
    if resposta.has_focus() {
        ui.painter().rect_stroke(rect, CornerRadius::same(RAIO_ETIQUETA), Stroke::new(1.5, p.destaque), egui::StrokeKind::Inside);
    }
    if ativo { resposta.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resposta }
}

/// Campo de texto com rótulo em cima, no estilo da Colmeia.
pub fn campo(ui: &mut egui::Ui, rotulo: &str, texto: &mut String, dica: &str) -> Response {
    let p = cores();
    ui.label(RichText::new(rotulo).color(p.suave).size(12.5));
    ui.add_space(2.0);
    let largura = ui.available_width();
    egui::Frame::new()
        .fill(fundo_campo(p, false))
        .stroke(Stroke::new(1.0, p.borda))
        .corner_radius(CornerRadius::same(RAIO_CONTROLE))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(texto)
                    .frame(egui::Frame::NONE)
                    .desired_width(largura - 22.0)
                    .font(FontId::proportional(14.0))
                    .hint_text(RichText::new(dica).color(p.suave)),
            )
        })
        .inner
}

/// O mesmo campo, com máscara: a cada tecla o texto volta no formato certo e o
/// cursor vai para o fim (onde a pessoa está digitando).
pub fn campo_mascarado(ui: &mut egui::Ui, rotulo: &str, texto: &mut String, dica: &str, m: crate::mascara::Mascara) -> Response {
    let resposta = campo(ui, rotulo, texto, dica);
    if resposta.changed() {
        mascarar(ui, &resposta, texto, m);
    }
    resposta
}

/// Aplica a máscara num campo que já foi desenhado.
pub fn mascarar(ui: &egui::Ui, resposta: &Response, texto: &mut String, m: crate::mascara::Mascara) {
    let novo = crate::mascara::aplicar(m, texto);
    if novo != *texto {
        *texto = novo;
        if let Some(mut estado) = egui::TextEdit::load_state(ui.ctx(), resposta.id) {
            let fim = egui::text::CCursor::new(texto.chars().count());
            estado.cursor.set_char_range(Some(egui::text::CCursorRange::one(fim)));
            estado.store(ui.ctx(), resposta.id);
        }
    }
}

/// Fundo de um campo de texto. Nos temas claros, o editável fica no tom mais
/// claro (como um papel em branco) e o só leitura no recuado; no escuro, o
/// recuado já se destaca do painel.
pub fn fundo_campo(p: &Paleta, so_leitura: bool) -> Color32 {
    if claro() && !so_leitura { p.superficie_alta } else { p.superficie }
}

/// Título e explicação de uma tela ou diálogo.
pub fn cabecalho(ui: &mut egui::Ui, titulo: &str, explicacao: &str) {
    let p = cores();
    ui.label(texto_forte(titulo, 19.0).color(p.texto));
    if !explicacao.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new(explicacao).color(p.suave).size(13.5));
    }
}

/// Moldura dos diálogos e da tela de entrada.
pub fn moldura_janela() -> egui::Frame {
    let p = cores();
    egui::Frame::new()
        .fill(p.superficie_alta)
        .stroke(Stroke::new(1.0, p.borda))
        .corner_radius(CornerRadius::same(RAIO_JANELA))
        .inner_margin(egui::Margin::same(24))
        .shadow(egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(if claro() { 40 } else { 110 }) })
}

/// Botão principal: pílula preenchida na cor de destaque, com um brilho
/// leve em cima e uma sombra curta embaixo, para parecer apertável. Com
/// o mouse em cima clareia, apertado escurece; inativo, cinza e sem clique.
pub fn botao_principal(ui: &mut egui::Ui, texto: &str, ativo: bool) -> Response {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), forte(13.0), Color32::PLACEHOLDER);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 28.0, ALTURA_BOTAO), if ativo { Sense::click() } else { Sense::hover() });
    let cor = if ativo { Color32::WHITE } else { p.suave };
    if ativo {
        pilula_de_destaque(ui, rect, resposta.id, resposta.hovered(), resposta.is_pointer_button_down_on());
    } else {
        ui.painter().rect(rect, CornerRadius::same(RAIO_CONTROLE), p.realce, Stroke::new(1.0, p.borda.gamma_multiply(0.5)), egui::StrokeKind::Inside);
    }
    if resposta.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(RAIO_CONTROLE + 2), Stroke::new(1.5, p.destaque), egui::StrokeKind::Outside);
    }
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    if ativo { resposta.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resposta }
}

/// O fundo de um botão principal: um violeta cheio (o destaque do tema
/// escuro é um lilás claro, bom para texto e ícones, mas lavado como
/// fundo de botão), a sombra de 1 px por baixo e o texto branco. Com o
/// mouse em cima clareia um pouco; apertado, escurece.
pub fn pilula_de_destaque(ui: &egui::Ui, rect: Rect, id: egui::Id, em_cima: bool, apertado: bool) {
    let p = cores();
    let raio = CornerRadius::same(RAIO_CONTROLE);
    let base = cor_do_botao_principal();
    let claro_em_cima = misturar(base, Color32::WHITE, 0.1);
    let mut fundo = cor_animada(ui, id.with("mouse"), em_cima, base, claro_em_cima);
    if apertado {
        fundo = misturar(base, Color32::BLACK, 0.18);
    }
    let pintor = ui.painter();
    pintor.rect_filled(rect.translate(vec2(0.0, 1.0)), raio, Color32::from_black_alpha(if claro() { 30 } else { 90 }));
    pintor.rect_filled(rect, raio, fundo);
    pintor.rect_stroke(rect, raio, Stroke::new(1.0, misturar(fundo, Color32::WHITE, 0.12)), egui::StrokeKind::Inside);
    let _ = p;
}

/// A cor cheia do botão principal: o destaque do tema claro (um violeta
/// fundo) em todos os temas, para o texto branco ter contraste.
pub fn cor_do_botao_principal() -> Color32 {
    let p = cores();
    if claro() { p.destaque } else { misturar(p.destaque, Color32::from_rgb(0x5b, 0x35, 0xd5), 0.8) }
}

/// Botão secundário: pílula discreta, sem seta (para ações, não para menus).
pub fn botao_secundario(ui: &mut egui::Ui, texto: &str) -> Response {
    botao_secundario_com(ui, texto, true)
}

/// Botão secundário que pode ficar inativo: texto suave, sem fundo e com a
/// borda apagada, para parecer do mesmo estado que o principal inativo.
pub fn botao_secundario_com(ui: &mut egui::Ui, texto: &str, ativo: bool) -> Response {
    let p = cores();
    let cor = if ativo { p.texto } else { p.suave };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), cor);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 24.0, ALTURA_CONTROLE), if ativo { Sense::click() } else { Sense::hover() });
    let (fundo, borda) = if ativo {
        (cor_animada(ui, resposta.id.with("mouse"), resposta.hovered(), p.superficie_alta, p.realce), p.borda)
    } else {
        (Color32::TRANSPARENT, p.borda.gamma_multiply(0.5))
    };
    // Com o foco do teclado (a confirmação de escrita começa em "Cancelar"), o contorno de foco.
    let borda = if resposta.has_focus() { Stroke::new(1.5, p.destaque) } else { Stroke::new(1.0, borda) };
    ui.painter().rect(rect, CornerRadius::same(RAIO_CONTROLE), fundo, borda, egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    if ativo { resposta.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resposta }
}

/// Botão de uma ação que encerra algo (parar agentes, por exemplo): pílula
/// com borda e texto na cor de erro, sem preencher (o principal continua
/// sendo o caminho seguro).
pub fn botao_alerta(ui: &mut egui::Ui, texto: &str) -> Response {
    botao_contorno(ui, texto, cores().erro)
}

/// Pílula com borda e texto na cor dada, sem preencher: a de erro para o que
/// apaga, a de alerta para o que muda dados sem apagar.
pub fn botao_contorno(ui: &mut egui::Ui, texto: &str, cor: Color32) -> Response {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), cor);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 28.0, 32.0), Sense::click());
    let fundo = cor_animada(ui, resposta.id.with("mouse"), resposta.hovered(), p.superficie_alta, misturar(p.superficie_alta, cor, 0.12));
    let borda = if resposta.has_focus() { Stroke::new(1.5, p.destaque) } else { Stroke::new(1.0, cor) };
    ui.painter().rect(rect, CornerRadius::same(16), fundo, borda, egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Os estilos dos botões de diálogo: todos com a mesma altura, os mesmos
/// cantos e a mesma fonte; muda só o peso visual.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EstiloBotao {
    /// O caminho recomendado, na cor da marca.
    Principal,
    /// Outra ação comum, com fundo baixo.
    Secundario,
    /// Uma ação que encerra algo, em vermelho suave e sem borda.
    Perigo,
    /// Adiar ou fechar, só o texto.
    Discreto,
}

const ALTURA_BOTAO_DIALOGO: f32 = 36.0;

/// Botão de diálogo: 16 px de cada lado do texto, cantos de 8 e o seminegrito da tela.
pub fn botao_dialogo(ui: &mut egui::Ui, texto: &str, estilo: EstiloBotao) -> Response {
    let p = cores();
    let fonte = forte(13.5);
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), fonte, Color32::PLACEHOLDER);
    let largura = (galeria.size().x + 32.0).max(72.0);
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, ALTURA_BOTAO_DIALOGO), Sense::click());
    let em_cima = resposta.hovered();
    let id = resposta.id.with("mouse");
    let texto_principal = if claro() { Color32::WHITE } else { p.fundo };
    let (fundo, cor) = match estilo {
        EstiloBotao::Principal => (cor_animada(ui, id, em_cima, p.destaque, misturar(p.destaque, Color32::WHITE, 0.12)), texto_principal),
        EstiloBotao::Secundario => (cor_animada(ui, id, em_cima, misturar(p.superficie, p.texto, 0.08), misturar(p.superficie, p.texto, 0.14)), p.texto),
        EstiloBotao::Perigo => (cor_animada(ui, id, em_cima, misturar(p.superficie, p.erro, 0.14), misturar(p.superficie, p.erro, 0.24)), p.erro),
        EstiloBotao::Discreto => (
            cor_animada(ui, id, em_cima, Color32::TRANSPARENT, misturar(p.superficie, p.texto, 0.07)),
            p.suave.lerp_to_gamma(p.texto, if em_cima { 1.0 } else { 0.0 }),
        ),
    };
    let cantos = CornerRadius::same(8);
    ui.painter().rect_filled(rect, cantos, fundo);
    if resposta.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(10), Stroke::new(1.5, p.destaque), egui::StrokeKind::Outside);
    }
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Estado de um agente (ou de uma tarefa concluída) como a tela mostra: a
/// mesma cor, forma e palavra no cartão, no painel, na abelha e na linha do tempo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EstadoVisual {
    Trabalhando,
    PedeAprovacao,
    /// Um pedido de consulta ao banco do agente espera a sua aprovação.
    PedeConsulta,
    SuaVez,
    Parado,
    Terminou,
    Interrompido,
    Erro,
    Concluiu,
}

impl EstadoVisual {
    pub fn cor(self) -> Color32 {
        let p = cores();
        match self {
            EstadoVisual::Trabalhando => p.ok,
            EstadoVisual::PedeAprovacao | EstadoVisual::PedeConsulta | EstadoVisual::SuaVez | EstadoVisual::Interrompido => p.alerta,
            EstadoVisual::Parado | EstadoVisual::Terminou => p.suave,
            EstadoVisual::Erro => p.erro,
            EstadoVisual::Concluiu => p.destaque,
        }
    }

    /// Palavra do selo.
    pub fn selo(self) -> &'static str {
        match self {
            EstadoVisual::Trabalhando => "Trabalhando",
            EstadoVisual::PedeAprovacao => "Pede aprovação",
            EstadoVisual::PedeConsulta => "Quer consultar o banco",
            EstadoVisual::SuaVez => "Sua vez",
            EstadoVisual::Parado => "Parado",
            EstadoVisual::Terminou => "Terminou",
            EstadoVisual::Interrompido => "Interrompido",
            EstadoVisual::Erro => "Erro",
            EstadoVisual::Concluiu => "Concluiu",
        }
    }

    /// Ponto cheio: está acontecendo ou pede você. Anel: parou. Assim os
    /// estados se separam mesmo sem distinguir a cor.
    pub fn cheio(self) -> bool {
        !matches!(self, EstadoVisual::Parado | EstadoVisual::Terminou | EstadoVisual::Interrompido)
    }

    /// Pede você: aparece na abelha, no aviso e no título da janela.
    pub fn pede_voce(self) -> bool {
        matches!(self, EstadoVisual::PedeAprovacao | EstadoVisual::PedeConsulta | EstadoVisual::SuaVez | EstadoVisual::Erro)
    }

    /// Espera uma resposta sua (sem contar o erro).
    pub fn espera_voce(self) -> bool {
        matches!(self, EstadoVisual::PedeAprovacao | EstadoVisual::PedeConsulta | EstadoVisual::SuaVez)
    }
}

/// Ponto de estado: cheio ou anel; o erro ganha um anel externo de leve.
pub fn ponto(pintor: &egui::Painter, centro: Pos2, raio: f32, estado: EstadoVisual) {
    let cor = estado.cor();
    if estado.cheio() {
        pintor.circle_filled(centro, raio, cor);
    } else {
        pintor.circle_stroke(centro, raio - 0.75, Stroke::new(1.5, cor));
    }
    if estado == EstadoVisual::Erro {
        pintor.circle_stroke(centro, raio + 2.5, Stroke::new(1.0, cor.gamma_multiply(0.4)));
    }
}

/// Etiqueta: texto na cor sobre um fundo bem leve da mesma cor. Serve para a
/// branch, o selo de estado e de coluna e o projeto na linha do tempo.
/// `pos` é o canto de cima à esquerda; devolve onde ficou.
pub fn etiqueta(pintor: &egui::Painter, pos: Pos2, texto: &str, fonte: FontId, cor: Color32) -> Rect {
    let galeria = pintor.layout_no_wrap(texto.to_owned(), fonte, cor);
    let rect = Rect::from_min_size(pos, vec2(galeria.size().x + 12.0, 19.0));
    pintor.rect_filled(rect, CornerRadius::same(RAIO_ETIQUETA), cor.gamma_multiply(0.14));
    pintor.galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    rect
}

/// Etiqueta dentro de um layout (ocupa o lugar dela na linha).
pub fn etiqueta_ui(ui: &mut egui::Ui, texto: &str, fonte: FontId, cor: Color32) -> Response {
    let largura = ui.painter().layout_no_wrap(texto.to_owned(), fonte.clone(), cor).size().x + 12.0;
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, 19.0), Sense::hover());
    etiqueta(ui.painter(), rect.min, texto, fonte, cor);
    resposta
}

/// Fonte das etiquetas de texto (selos de estado, coluna e projeto).
pub fn fonte_etiqueta() -> FontId {
    forte(11.5)
}

/// Fonte dos títulos de seção em caixa alta ("PROJETOS E O QUE ESTÁ
/// RODANDO", "ESPERAM VOCÊ", "MUDOU NESTA BRANCH"), em suave.
pub fn fonte_secao() -> FontId {
    forte(10.5)
}

/// Rótulo da pílula de cada coluna, no feminino de "tarefa": o mesmo no
/// cabeçalho da tarefa, na linha do tempo, na Daily, na Sprint e no slide
/// (o nome da coluna no quadro continua "Revisão", "Concluído").
pub fn rotulo_coluna(coluna: crate::dados::Coluna) -> &'static str {
    use crate::dados::Coluna;
    match coluna {
        Coluna::Backlog => "Backlog",
        Coluna::Trabalhando => "Trabalhando",
        Coluna::AguardandoVoce => "Aguardando você",
        Coluna::Revisao => "Em revisão",
        Coluna::Concluido => "Concluída",
    }
}

/// Forma da marca de estado, para o estado não depender só da cor (no tema
/// leitura, destaque, alerta e erro são tons próximos): cheia para concluída,
/// em revisão e trabalhando; anel para o que espera (você ou parado); anel
/// grosso para erro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Marca {
    Cheia,
    Anel,
    AnelGrosso,
}

pub fn marca(pintor: &egui::Painter, centro: Pos2, raio: f32, cor: Color32, marca: Marca) {
    match marca {
        Marca::Cheia => {
            pintor.circle_filled(centro, raio, cor);
        }
        Marca::Anel => {
            pintor.circle_stroke(centro, raio - 0.75, Stroke::new(1.5, cor));
        }
        Marca::AnelGrosso => {
            let grossura = (raio * 0.55).max(2.5);
            pintor.circle_stroke(centro, raio - grossura / 2.0, Stroke::new(grossura, cor));
        }
    }
}

/// Estado de uma tarefa no registro (linha do tempo, Daily, Sprint e slide):
/// cor, rótulo e marca, de um lugar só. `coluna` é a chave do núcleo.
pub fn estado_da_tarefa(coluna: &str, erro: bool, removida: bool) -> (Color32, &'static str, Marca) {
    use crate::dados::Coluna;
    let p = cores();
    if removida {
        return (p.suave, "Removida", Marca::Anel);
    }
    let conhecida = Coluna::TODAS.into_iter().find(|c| c.chave() == coluna);
    if erro && conhecida != Some(Coluna::Concluido) {
        return (p.erro, "Com erro", Marca::AnelGrosso);
    }
    match conhecida {
        Some(c @ (Coluna::Concluido | Coluna::Revisao | Coluna::Trabalhando)) => (cor_coluna(c), rotulo_coluna(c), Marca::Cheia),
        Some(c) => (cor_coluna(c), rotulo_coluna(c), Marca::Anel),
        None => (p.suave, "Parada", Marca::Anel),
    }
}

/// Cor de cada coluna, usada no selo do cabeçalho da tarefa.
pub fn cor_coluna(coluna: crate::dados::Coluna) -> Color32 {
    use crate::dados::Coluna;
    let p = cores();
    match coluna {
        Coluna::Backlog => p.suave,
        Coluna::Trabalhando => p.ok,
        Coluna::AguardandoVoce => p.alerta,
        Coluna::Revisao => p.texto,
        Coluna::Concluido => p.concluido,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icone {
    Mais,
    Fechar,
    Anterior,
    Proximo,
    // Lousa: a barra de ferramentas e o zoom.
    Nota,
    Texto,
    Codigo,
    Imagem,
    Video,
    Tarefa,
    Ligacao,
    Menos,
    MaisZoom,
    Ajustar,
    Lousa,
    Duplicar,
    /// Copiar para a área de transferência.
    Copiar,
    Apagar,
    // Bancos de dados: a árvore, os selos da conexão e o cancelar.
    Banco,
    Esquema,
    Tabela,
    Visao,
    Lapis,
    Agente,
    Parar,
    // O trilho da barra lateral.
    Grade,
    /// A Visão geral do workspace.
    Casa,
    Painel,
    // O quadro e as abas do topo.
    Coluna,
    Relogio,
    Olho,
    Check,
    Ciclo,
    Apresentar,
    Calendario,
    // A aba Conversas da tela principal.
    Conversa,
    // As abas da tarefa.
    Terminal,
    Pasta,
    Globo,
    // O ditado na caixa de mensagem.
    Microfone,
    // A base de conhecimento do workspace.
    Livro,
    // A versão nova, no trilho.
    Atualizar,
    /// Subir um nível (a migalha da árvore de arquivos).
    Subir,
}

/// Botão só com ícone, desenhado (a fonte não garante os símbolos): sem
/// fundo parado, `realce` ao passar o mouse.
pub fn botao_icone(ui: &mut egui::Ui, icone: Icone, lado: f32) -> Response {
    let (rect, resposta) = ui.allocate_exact_size(vec2(lado, lado), Sense::click());
    pintar_icone(ui, rect, icone, &resposta);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// O mesmo botão num retângulo fixo (por cima de um cartão, por exemplo).
pub fn botao_icone_em(ui: &mut egui::Ui, rect: Rect, id: egui::Id, icone: Icone) -> Response {
    let resposta = ui.interact(rect, id, Sense::click());
    pintar_icone(ui, rect, icone, &resposta);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botão de ícone que pode ficar inativo: o ícone apagado, sem fundo ao passar o mouse.
pub fn botao_icone_com(ui: &mut egui::Ui, icone: Icone, lado: f32, ativo: bool) -> Response {
    if ativo {
        return botao_icone(ui, icone, lado);
    }
    let (rect, resposta) = ui.allocate_exact_size(vec2(lado, lado), Sense::hover());
    desenhar_icone(ui.painter(), rect.center(), icone, cores().suave.gamma_multiply(0.5));
    resposta
}

fn pintar_icone(ui: &egui::Ui, rect: Rect, icone: Icone, resposta: &Response) {
    let p = cores();
    fundo_ao_passar(ui, resposta, rect, RAIO_CONTROLE, true);
    let cor = cor_animada(ui, resposta.id.with("cor"), resposta.hovered(), p.suave, if icone == Icone::Apagar { p.erro } else { p.texto });
    desenhar_icone(ui.painter(), rect.center(), icone, cor);
}

/// O desenho de um ícone em 16×16 (traço de 1,5), centrado em `c`.
pub fn desenhar_icone(pintor: &egui::Painter, c: Pos2, icone: Icone, cor: Color32) {
    let traco = Stroke::new(1.5, cor);
    let caixa = |l: f32, a: f32| Rect::from_center_size(c, vec2(l, a));
    match icone {
        Icone::Mais => {
            for dx in [-5.0, 0.0, 5.0] {
                pintor.circle_filled(c + vec2(dx, 0.0), 1.6, cor);
            }
        }
        Icone::Casa => {
            pintor.add(Shape::line(vec![c + vec2(-6.5, -0.5), c + vec2(0.0, -6.5), c + vec2(6.5, -0.5)], traco));
            let corpo = Rect::from_min_max(c + vec2(-4.5, -2.0), c + vec2(4.5, 6.0));
            pintor.rect_stroke(corpo, CornerRadius::same(1), traco, egui::StrokeKind::Middle);
            pintor.line_segment([c + vec2(0.0, 2.5), c + vec2(0.0, 6.0)], traco);
        }
        Icone::Fechar => {
            let m = 4.5;
            pintor.line_segment([c + vec2(-m, -m), c + vec2(m, m)], traco);
            pintor.line_segment([c + vec2(-m, m), c + vec2(m, -m)], traco);
        }
        Icone::Subir => {
            pintor.line_segment([c + vec2(0.0, -5.5), c + vec2(0.0, 5.5)], traco);
            pintor.add(Shape::line(vec![c + vec2(-4.0, -1.5), c + vec2(0.0, -5.5), c + vec2(4.0, -1.5)], traco));
        }
        Icone::Anterior | Icone::Proximo => {
            let lado = if icone == Icone::Anterior { 1.0 } else { -1.0 };
            let pontos = vec![c + vec2(2.5 * lado, -5.0), c + vec2(-2.5 * lado, 0.0), c + vec2(2.5 * lado, 5.0)];
            pintor.add(Shape::line(pontos, Stroke::new(1.5, cor)));
        }
        Icone::Nota => {
            // Quadrado com o canto de baixo à direita dobrado.
            let r = caixa(13.0, 13.0);
            let dobra = 4.5;
            let contorno =
                vec![r.left_top(), r.right_top(), r.right_bottom() - vec2(0.0, dobra), r.right_bottom() - vec2(dobra, 0.0), r.left_bottom(), r.left_top()];
            pintor.add(Shape::line(contorno, traco));
            pintor
                .add(Shape::line(vec![r.right_bottom() - vec2(0.0, dobra), r.right_bottom() - vec2(dobra, dobra), r.right_bottom() - vec2(dobra, 0.0)], traco));
        }
        Icone::Texto => {
            pintor.line_segment([c + vec2(-5.5, -5.5), c + vec2(5.5, -5.5)], traco);
            pintor.line_segment([c + vec2(0.0, -5.5), c + vec2(0.0, 6.0)], traco);
        }
        Icone::Codigo => {
            pintor.add(Shape::line(vec![c + vec2(-2.5, -5.0), c + vec2(-6.5, 0.0), c + vec2(-2.5, 5.0)], traco));
            pintor.add(Shape::line(vec![c + vec2(2.5, -5.0), c + vec2(6.5, 0.0), c + vec2(2.5, 5.0)], traco));
        }
        Icone::Imagem => {
            let r = caixa(15.0, 12.0);
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.add(Shape::line(
                vec![r.left_bottom() + vec2(1.5, -2.0), c + vec2(-1.5, 0.5), c + vec2(1.5, 3.0), c + vec2(4.0, 0.5), r.right_bottom() + vec2(-1.5, -2.0)],
                traco,
            ));
            pintor.circle_filled(c + vec2(3.5, -2.5), 1.4, cor);
        }
        Icone::Video => {
            let r = caixa(15.0, 12.0);
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            play(pintor, c, 3.0, cor);
        }
        Icone::Tarefa => {
            let r = caixa(15.0, 11.0);
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.line_segment([r.left_top() + vec2(3.0, 3.5), r.right_top() + vec2(-3.0, 3.5)], traco);
            pintor.circle_filled(r.left_bottom() + vec2(4.0, -3.0), 1.5, cor);
        }
        Icone::Ligacao => {
            let (a, b) = (c + vec2(-6.0, 4.0), c + vec2(5.0, -4.0));
            pintor.circle_filled(a, 1.8, cor);
            for forma in Shape::dashed_line(&[a, b - vec2(2.0, -1.5)], traco, 2.5, 2.0) {
                pintor.add(forma);
            }
            let direcao = (b - a).normalized();
            let normal = vec2(-direcao.y, direcao.x);
            pintor.add(Shape::convex_polygon(vec![b, b - direcao * 4.5 + normal * 2.5, b - direcao * 4.5 - normal * 2.5], cor, Stroke::NONE));
        }
        Icone::Menos => {
            pintor.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], traco);
        }
        Icone::MaisZoom => {
            pintor.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], traco);
            pintor.line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], traco);
        }
        Icone::Ajustar => {
            let (m, p) = (6.0, 3.0);
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let canto = c + vec2(m * sx, m * sy);
                pintor.add(Shape::line(vec![canto - vec2(0.0, p * sy), canto, canto - vec2(p * sx, 0.0)], traco));
            }
        }
        Icone::Lousa => {
            let r = caixa(13.0, 11.0);
            pintor.rect_stroke(r, CornerRadius::same(3), traco, egui::StrokeKind::Middle);
            pintor.line_segment([r.left_top() + vec2(3.0, 4.0), r.left_top() + vec2(8.0, 4.0)], traco);
            pintor.line_segment([r.left_top() + vec2(3.0, 7.0), r.left_top() + vec2(6.5, 7.0)], traco);
        }
        Icone::Duplicar => {
            pintor.rect_stroke(Rect::from_min_size(c + vec2(-6.0, -6.0), vec2(9.0, 9.0)), CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.rect_stroke(Rect::from_min_size(c + vec2(-3.0, -3.0), vec2(9.0, 9.0)), CornerRadius::same(2), traco, egui::StrokeKind::Middle);
        }
        Icone::Copiar => {
            // A folha da frente inteira; da de trás, só o que ela não cobre.
            pintor.rect_stroke(Rect::from_min_size(c + vec2(-2.5, -2.5), vec2(9.0, 9.0)), CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            let atras = [(-4.7, 2.5), (-5.9, 2.0), (-6.5, 0.8), (-6.5, -4.5), (-5.9, -5.9), (-4.5, -6.5), (0.8, -6.5), (2.0, -5.9), (2.5, -4.7)];
            pintor.add(Shape::line(atras.map(|(x, y)| c + vec2(x, y)).to_vec(), traco));
        }
        Icone::Apagar => {
            pintor.line_segment([c + vec2(-6.0, -4.0), c + vec2(6.0, -4.0)], traco);
            pintor.line_segment([c + vec2(-2.0, -6.0), c + vec2(2.0, -6.0)], traco);
            pintor.add(Shape::line(vec![c + vec2(-4.5, -4.0), c + vec2(-3.5, 6.0), c + vec2(3.5, 6.0), c + vec2(4.5, -4.0)], traco));
        }
        Icone::Banco => {
            // Cilindro: a elipse de cima, as laterais e o arco de baixo.
            let topo = c + vec2(0.0, -5.0);
            pintor.add(Shape::ellipse_stroke(topo, vec2(6.0, 2.0), traco));
            pintor.line_segment([topo + vec2(-6.0, 0.0), topo + vec2(-6.0, 10.0)], traco);
            pintor.line_segment([topo + vec2(6.0, 0.0), topo + vec2(6.0, 10.0)], traco);
            let arco: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 12.0;
                    topo + vec2(6.0 * a.cos(), 10.0 + 2.0 * a.sin())
                })
                .collect();
            pintor.add(Shape::line(arco, traco));
        }
        Icone::Esquema => {
            pintor.rect_stroke(Rect::from_min_size(c + vec2(-5.5, -5.5), vec2(7.0, 7.0)), CornerRadius::same(1), traco, egui::StrokeKind::Middle);
            pintor.rect_stroke(Rect::from_min_size(c + vec2(-1.5, -1.5), vec2(7.0, 7.0)), CornerRadius::same(1), traco, egui::StrokeKind::Middle);
        }
        Icone::Tabela | Icone::Visao => {
            let r = caixa(12.0, 10.0);
            if icone == Icone::Tabela {
                pintor.rect_stroke(r, CornerRadius::same(1), traco, egui::StrokeKind::Middle);
            } else {
                let contorno = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                for forma in Shape::dashed_line(&contorno, traco, 3.0, 2.0) {
                    pintor.add(forma);
                }
            }
            pintor.line_segment([r.left_top() + vec2(0.0, 3.0), r.right_top() + vec2(0.0, 3.0)], traco);
            pintor.line_segment([r.center_top() + vec2(0.0, 3.0), r.center_bottom()], traco);
        }
        Icone::Atualizar => {
            // Uma seta para cima saindo de uma bandeja.
            pintor.line_segment([c + vec2(0.0, 3.0), c + vec2(0.0, -6.0)], traco);
            pintor.add(Shape::line(vec![c + vec2(-3.5, -2.5), c + vec2(0.0, -6.0), c + vec2(3.5, -2.5)], traco));
            pintor.add(Shape::line(vec![c + vec2(-6.5, 1.5), c + vec2(-6.5, 6.0), c + vec2(6.5, 6.0), c + vec2(6.5, 1.5)], traco));
        }
        Icone::Livro => {
            // Livro aberto: as duas páginas a partir da lombada, um pouco
            // caídas para fora, e uma linha de texto em cada.
            let lombada = [c + vec2(0.0, -4.0), c + vec2(0.0, 6.0)];
            pintor.line_segment(lombada, traco);
            for lado in [-1.0f32, 1.0] {
                let pagina = vec![c + vec2(0.0, -4.0), c + vec2(6.5 * lado, -5.5), c + vec2(6.5 * lado, 4.5), c + vec2(0.0, 6.0)];
                pintor.add(Shape::line(pagina, traco));
                pintor.line_segment([c + vec2(2.0 * lado, -1.5), c + vec2(4.5 * lado, -2.0)], traco);
                pintor.line_segment([c + vec2(2.0 * lado, 1.5), c + vec2(4.5 * lado, 1.0)], traco);
            }
        }
        Icone::Lapis => {
            // Lápis inclinado em 14 px: corpo de 2 traços paralelos (4 px de
            // largura), a ponta em triângulo e a faixa da borracha.
            let d = vec2(1.0, -1.0) / std::f32::consts::SQRT_2;
            let n = vec2(1.0, 1.0) / std::f32::consts::SQRT_2;
            let ponta = c + vec2(-5.5, 5.5);
            let fim = c + vec2(5.5, -5.5);
            let base = ponta + d * 4.5;
            let meia = 2.0;
            let corpo = vec![base + n * meia, fim + n * meia, fim - n * meia, base - n * meia];
            pintor.add(Shape::closed_line(corpo, traco));
            pintor.add(Shape::line(vec![base + n * meia, ponta, base - n * meia], traco));
            let faixa = fim - d * 3.0;
            pintor.line_segment([faixa + n * meia, faixa - n * meia], traco);
            pintor.circle_filled(ponta + d * 1.0, 1.0, cor);
        }
        Icone::Agente => {
            // O favo do logo, só o contorno.
            let pontos: Vec<Pos2> = (0..=6)
                .map(|i| {
                    let a = std::f32::consts::FRAC_PI_3 * i as f32 + std::f32::consts::FRAC_PI_6;
                    c + vec2(5.5 * a.cos(), 5.5 * a.sin())
                })
                .collect();
            pintor.add(Shape::line(pontos, traco));
        }
        Icone::Parar => {
            pintor.rect_filled(caixa(9.0, 9.0), CornerRadius::same(2), cor);
        }
        Icone::Microfone => {
            // A cápsula, o arco do suporte e a haste com o pé.
            pintor.rect_stroke(Rect::from_center_size(c + vec2(0.0, -2.5), vec2(6.0, 10.0)), CornerRadius::same(3), traco, egui::StrokeKind::Middle);
            let arco: Vec<Pos2> = (0..=10)
                .map(|i| c + vec2(-5.0 * (std::f32::consts::PI * i as f32 / 10.0).cos(), -1.0 + 4.0 * (std::f32::consts::PI * i as f32 / 10.0).sin()))
                .collect();
            pintor.add(Shape::line(arco, traco));
            pintor.line_segment([c + vec2(0.0, 3.0), c + vec2(0.0, 6.5)], traco);
            pintor.line_segment([c + vec2(-3.0, 6.5), c + vec2(3.0, 6.5)], traco);
        }
        Icone::Grade => {
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                pintor.rect_stroke(Rect::from_center_size(c + vec2(dx, dy), vec2(5.5, 5.5)), CornerRadius::same(1), traco, egui::StrokeKind::Middle);
            }
        }
        Icone::Painel => {
            // A janela com a coluna da lateral à esquerda.
            let r = caixa(15.0, 13.0);
            pintor.rect_stroke(r, CornerRadius::same(3), traco, egui::StrokeKind::Middle);
            pintor.line_segment([r.left_top() + vec2(5.0, 0.0), r.left_bottom() + vec2(5.0, 0.0)], traco);
        }
        Icone::Coluna => {
            // Uma coluna com dois cartões.
            let r = caixa(12.0, 14.0);
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.line_segment([r.left_top() + vec2(3.0, 4.0), r.right_top() + vec2(-3.0, 4.0)], traco);
            pintor.line_segment([r.left_top() + vec2(3.0, 8.0), r.right_top() + vec2(-3.0, 8.0)], traco);
        }
        Icone::Relogio => {
            pintor.circle_stroke(c, 6.5, traco);
            pintor.add(Shape::line(vec![c + vec2(0.0, -3.5), c, c + vec2(2.5, 2.0)], traco));
        }
        Icone::Olho => {
            let borda = |s: f32| -> Vec<Pos2> {
                (0..=12).map(|i| c + vec2(-7.0 + 14.0 * i as f32 / 12.0, s * 4.5 * (std::f32::consts::PI * i as f32 / 12.0).sin())).collect()
            };
            pintor.add(Shape::line(borda(-1.0), traco));
            pintor.add(Shape::line(borda(1.0), traco));
            pintor.circle_stroke(c, 2.0, traco);
        }
        Icone::Check => {
            pintor.add(Shape::line(vec![c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0), c + vec2(5.5, -4.0)], Stroke::new(1.8, cor)));
        }
        Icone::Ciclo => {
            // Dois arcos com a ponta de seta: anda sozinha.
            for meia in [0.0, std::f32::consts::PI] {
                let arco: Vec<Pos2> = (0..=10)
                    .map(|i| {
                        let a = meia + 0.35 + 2.4 * i as f32 / 10.0;
                        c + vec2(5.5 * a.cos(), 5.5 * a.sin())
                    })
                    .collect();
                let fim = arco[arco.len() - 1];
                let a = meia + 2.75;
                let (tangente, raio) = (vec2(-a.sin(), a.cos()), vec2(a.cos(), a.sin()));
                pintor.add(Shape::line(arco, traco));
                pintor.add(Shape::convex_polygon(vec![fim + tangente * 2.5, fim - raio * 2.2, fim + raio * 2.2], cor, Stroke::NONE));
            }
        }
        Icone::Apresentar => {
            let r = Rect::from_center_size(c + vec2(0.0, -1.5), vec2(15.0, 10.0));
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.line_segment([r.center_bottom(), r.center_bottom() + vec2(0.0, 4.0)], traco);
            pintor.line_segment([r.center_bottom() + vec2(-3.0, 4.0), r.center_bottom() + vec2(3.0, 4.0)], traco);
        }
        Icone::Calendario => {
            let r = Rect::from_center_size(c + vec2(0.0, 0.5), vec2(14.0, 13.0));
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.line_segment([r.left_top() + vec2(0.0, 4.0), r.right_top() + vec2(0.0, 4.0)], traco);
            pintor.line_segment([r.left_top() + vec2(4.0, -2.0), r.left_top() + vec2(4.0, 1.5)], traco);
            pintor.line_segment([r.right_top() + vec2(-4.0, -2.0), r.right_top() + vec2(-4.0, 1.5)], traco);
        }
        Icone::Conversa => {
            // Balão de fala: a caixa arredondada com o rabinho embaixo à
            // esquerda e duas linhas de texto.
            let r = Rect::from_center_size(c + vec2(0.0, -1.5), vec2(15.0, 11.0));
            pintor.rect_stroke(r, CornerRadius::same(3), traco, egui::StrokeKind::Middle);
            pintor.add(Shape::line(vec![r.left_bottom() + vec2(3.0, 0.0), r.left_bottom() + vec2(3.0, 4.0), r.left_bottom() + vec2(7.5, 0.0)], traco));
            pintor.line_segment([r.left_top() + vec2(4.0, 4.0), r.right_top() + vec2(-4.0, 4.0)], traco);
            pintor.line_segment([r.left_top() + vec2(4.0, 7.0), r.right_top() + vec2(-6.5, 7.0)], traco);
        }
        Icone::Terminal => {
            let r = caixa(15.0, 12.0);
            pintor.rect_stroke(r, CornerRadius::same(2), traco, egui::StrokeKind::Middle);
            pintor.add(Shape::line(vec![r.left_top() + vec2(3.0, 3.5), r.left_top() + vec2(5.5, 6.0), r.left_top() + vec2(3.0, 8.5)], traco));
            pintor.line_segment([r.left_top() + vec2(7.5, 8.5), r.left_top() + vec2(11.0, 8.5)], traco);
        }
        Icone::Pasta => {
            let r = Rect::from_center_size(c + vec2(0.0, 0.5), vec2(15.0, 11.0));
            let aba = vec![r.left_top(), r.left_top() + vec2(5.0, 0.0), r.left_top() + vec2(6.5, 2.0), r.right_top() + vec2(0.0, 2.0)];
            pintor.add(Shape::line(aba, traco));
            pintor.rect_stroke(Rect::from_min_max(r.left_top() + vec2(0.0, 2.0), r.max), CornerRadius::same(2), traco, egui::StrokeKind::Middle);
        }
        Icone::Globo => {
            pintor.circle_stroke(c, 6.5, traco);
            pintor.line_segment([c + vec2(-6.5, 0.0), c + vec2(6.5, 0.0)], traco);
            let meridiano: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 12.0 - 0.5);
                    c + vec2(3.0 * a.cos(), 6.5 * a.sin())
                })
                .collect();
            pintor.add(Shape::line(meridiano.clone(), traco));
            pintor.add(Shape::line(meridiano.into_iter().map(|q| pos2(2.0 * c.x - q.x, q.y)).collect(), traco));
        }
    }
}

/// O anel de uso (contexto do agente): o fundo em `realce` e o arco de 0 a
/// 1 em `cor`, começando no topo, no sentido do relógio.
pub fn anel(pintor: &egui::Painter, centro: Pos2, raio: f32, espessura: f32, parte: f32, cor: Color32) {
    let p = cores();
    pintor.circle_stroke(centro, raio, Stroke::new(espessura, p.realce));
    let parte = parte.clamp(0.0, 1.0);
    if parte <= 0.0 {
        return;
    }
    let passos = ((48.0 * parte).ceil() as usize).max(2);
    let pontos: Vec<Pos2> = (0..=passos)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * parte * i as f32 / passos as f32;
            centro + vec2(a.cos(), a.sin()) * raio
        })
        .collect();
    pintor.add(Shape::line(pontos, Stroke::new(espessura, cor)));
}

/// Divisória arrastável entre duas superfícies: invisível parada (o vão de
/// 8 px já separa), um traço de 2 px no destaque com o mouse ou arrastando.
/// Devolve quanto foi arrastado neste quadro.
pub fn divisoria(ui: &mut egui::Ui, rect: Rect, id: egui::Id, vertical: bool) -> f32 {
    let p = cores();
    let resposta = ui.interact(rect, id, Sense::drag());
    let cursor = if vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
    let resposta = resposta.on_hover_cursor(cursor);
    if resposta.hovered() || resposta.dragged() {
        let traco = if vertical {
            Rect::from_center_size(rect.center(), vec2(2.0, rect.height()))
        } else {
            Rect::from_center_size(rect.center(), vec2(rect.width(), 2.0))
        };
        ui.painter().rect_filled(traco, CornerRadius::same(1), p.destaque.gamma_multiply(0.6));
    }
    if resposta.dragged_by(egui::PointerButton::Primary) {
        let d = resposta.drag_delta();
        if vertical { d.x } else { d.y }
    } else {
        0.0
    }
}

/// Contador de pedidos pendentes: pílula de 18 px na cor de alerta, com o
/// número (9+ acima de nove). `centro_direito` é o meio da borda direita;
/// `anel`, um contorno de 2 px na cor de baixo, para soltar do que ele cobre.
pub fn contador(pintor: &egui::Painter, centro_direito: Pos2, n: usize, anel: Option<Color32>) -> Rect {
    let texto = if n > 9 { "9+".to_string() } else { n.to_string() };
    let galeria = pintor.layout_no_wrap(texto, forte(11.5), sobre_destaque());
    let largura = (galeria.size().x + 10.0).max(18.0);
    let rect = Rect::from_min_max(pos2(centro_direito.x - largura, centro_direito.y - 9.0), pos2(centro_direito.x, centro_direito.y + 9.0));
    if let Some(cor) = anel {
        pintor.rect_filled(rect.expand(2.0), CornerRadius::same(11), cor);
    }
    pintor.rect_filled(rect, CornerRadius::same(9), cores().alerta);
    pintor.galley(rect.center() - galeria.size() / 2.0, galeria, sobre_destaque());
    rect
}

/// Caixa de marcar que pode ficar inativa (contorno apagado, texto suave, sem clique).
pub fn caixa_marcar_com(ui: &mut egui::Ui, texto: &str, marcada: &mut bool, ativa: bool) -> Response {
    if ativa {
        return caixa_marcar(ui, texto, marcada);
    }
    // Inativa, ela mostra o último valor conhecido (marcada ou não), apagada:
    // nunca diz o contrário do que a página mostra. A borda `suave` a 0.6 passa
    // de 3:1 sobre o fundo (elemento que não é texto).
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.5), p.suave);
    let (rect, resposta) = ui.allocate_exact_size(vec2(16.0 + 8.0 + galeria.size().x, 24.0_f32.max(galeria.size().y)), Sense::hover());
    let caixa = Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(16.0, 16.0));
    let apagada = p.suave.gamma_multiply(0.6);
    if *marcada {
        ui.painter().rect_filled(caixa, CornerRadius::same(4), apagada);
        let cor = if claro() { Color32::WHITE } else { p.fundo };
        let visto = vec![caixa.left_center() + vec2(3.5, 0.5), caixa.center() + vec2(-1.0, 3.5), caixa.right_center() + vec2(-3.5, -3.5)];
        ui.painter().add(Shape::line(visto, Stroke::new(2.0, cor)));
    } else {
        ui.painter().rect(caixa, CornerRadius::same(4), Color32::TRANSPARENT, Stroke::new(1.5, apagada), egui::StrokeKind::Inside);
    }
    ui.painter().galley(pos2(caixa.right() + 8.0, rect.center().y - galeria.size().y / 2.0), galeria, p.suave);
    resposta
}

/// ↗ desenhado em 10×10: a diagonal e o canto (a fonte não garante o símbolo).
pub fn externo(pintor: &egui::Painter, centro: Pos2, cor: Color32) {
    let traco = Stroke::new(1.5, cor);
    pintor.line_segment([centro + vec2(-3.5, 3.5), centro + vec2(3.5, -3.5)], traco);
    pintor.add(Shape::line(vec![centro + vec2(-1.0, -3.5), centro + vec2(3.5, -3.5), centro + vec2(3.5, 1.0)], traco));
}

/// Fundo da linha escolhida (árvore de arquivos, item com o cursor do
/// teclado): opaco e diferente do `realce` do mouse. Texto secundário sobre
/// ele vai em `texto` (o `suave` não passa de 4,5).
/// Nos temas claros a mistura é maior (26%): com 10%, a linha escolhida ficava mais
/// clara que o `realce` do mouse e parecia sumir quando o mouse passava por
/// outra linha. Quem desenha soma uma barrinha `destaque` na borda esquerda.
pub fn fundo_escolhido() -> Color32 {
    escolhido_em(cores(), claro())
}

fn escolhido_em(p: &Paleta, eh_claro: bool) -> Color32 {
    misturar(p.superficie_alta, p.destaque, if eh_claro { 0.26 } else { 0.16 })
}

/// Moldura das peças que flutuam presas a um botão (caixa de pedido,
/// endereço do navegador, gaveta de arquivos): a do aviso, como função.
///
/// Nos temas claros, o contorno é mais escuro e a sombra mais forte: a peça
/// abre sobre capturas que podem ter a mesma cor dela (o creme do Leitura).
pub fn moldura_flutuante() -> egui::Frame {
    let p = cores();
    let (contorno, sombra) = if claro() {
        (misturar(p.borda, p.texto, 0.3), egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(64) })
    } else {
        (p.borda, sombra(6, 18))
    };
    egui::Frame::new()
        .fill(p.superficie_alta)
        .stroke(Stroke::new(1.0, contorno))
        .corner_radius(CornerRadius::same(RAIO_SUPERFICIE))
        .inner_margin(egui::Margin::same(16))
        .shadow(sombra)
}

/// Largura do botão dividido. O lugar do ponto de estado é sempre reservado:
/// o botão não muda de tamanho (nem de lugar) quando o estado muda.
pub fn largura_botao_dividido(pintor: &egui::Painter, texto: &str) -> f32 {
    let w = pintor.layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), Color32::WHITE).size().x;
    14.0 + 14.0 + w + 12.0 + 1.0 + 28.0
}

/// Botão com duas partes: a ação principal à esquerda (com um ponto de
/// estado: cheio na cor dada, ou um anel `suave` quando não há estado) e o
/// menu (▾) à direita. Devolve as duas respostas.
pub fn botao_dividido(ui: &mut egui::Ui, texto: &str, ponto: Option<Color32>) -> (Response, Response) {
    let p = cores();
    let largura = largura_botao_dividido(ui.painter(), texto);
    let (rect, _) = ui.allocate_exact_size(vec2(largura, 32.0), Sense::hover());
    let esquerda = Rect::from_min_max(rect.min, pos2(rect.right() - 29.0, rect.bottom()));
    let direita = Rect::from_min_max(pos2(rect.right() - 28.0, rect.top()), rect.max);
    let r_esq = ui.interact(esquerda, ui.id().with(("dividido", texto, 0)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let r_dir = ui.interact(direita, ui.id().with(("dividido", texto, 1)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let pintor = ui.painter();
    pintor.rect(rect, CornerRadius::same(16), p.superficie_alta, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
    // O realce cobre só a metade sob o mouse.
    for (resposta, parte, cantos) in
        [(&r_esq, esquerda, CornerRadius { nw: 15, sw: 15, ne: 0, se: 0 }), (&r_dir, direita, CornerRadius { nw: 0, sw: 0, ne: 15, se: 15 })]
    {
        let t = transicao(ui, resposta.id.with("mouse"), resposta.hovered());
        if t > 0.0 {
            pintor.rect_filled(parte.shrink(1.0), cantos, p.realce.gamma_multiply(t));
        }
    }
    let x = rect.left() + 14.0;
    match ponto {
        Some(cor) => {
            pintor.circle_filled(pos2(x + 3.5, rect.center().y), 3.5, cor);
        }
        None => {
            pintor.circle_stroke(pos2(x + 3.5, rect.center().y), 3.0, Stroke::new(1.0, p.suave));
        }
    }
    let x = x + 14.0;
    let galeria = pintor.layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), p.texto);
    pintor.galley(pos2(x, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
    pintor.line_segment([pos2(direita.left() - 0.5, rect.top() + 8.0), pos2(direita.left() - 0.5, rect.bottom() - 8.0)], Stroke::new(1.0, p.borda));
    seta(pintor, pos2(direita.center().x, rect.center().y + 0.5), if r_dir.hovered() { p.texto } else { p.suave });
    (r_esq, r_dir)
}

/// Triângulo de "tocar", um pouco à direita do centro (o centro visual dele).
pub fn play(pintor: &egui::Painter, centro: Pos2, tamanho: f32, cor: Color32) {
    let c = centro + vec2(tamanho * 0.15, 0.0);
    let pontos = vec![c + vec2(-tamanho * 0.6, -tamanho), c + vec2(tamanho, 0.0), c + vec2(-tamanho * 0.6, tamanho)];
    pintor.add(Shape::convex_polygon(pontos, cor, Stroke::NONE));
}

/// Cor do texto (ou do ícone) sobre o destaque, como no botão principal.
pub fn sobre_destaque() -> Color32 {
    if claro() { Color32::WHITE } else { cores().janela }
}

/// Pílula de estado: ponto na cor do estado e a palavra na cor do texto, sobre
/// o fundo tingido (legível nos três temas, mesmo no telão). `cheio`: ponto
/// cheio ou anel; `ponto` falso deixa só a palavra (o chip neutro do projeto).
/// `pos` é o canto de cima à esquerda; devolve onde ficou.
pub struct Pilula<'a> {
    pub texto: &'a str,
    pub cor: Color32,
    pub cheio: bool,
    pub ponto: bool,
    pub grande: bool,
}

impl<'a> Pilula<'a> {
    pub fn grande(mut self) -> Self {
        self.grande = true;
        self
    }

    pub fn neutra(texto: &'a str) -> Self {
        Pilula { texto, cor: cores().suave, cheio: true, ponto: false, grande: false }
    }

    fn medidas(&self) -> (f32, f32, f32, FontId) {
        if self.grande { (32.0, 14.0, 5.0, forte(15.0)) } else { (22.0, 10.0, 3.5, forte(12.0)) }
    }

    pub fn largura(&self, pintor: &egui::Painter) -> f32 {
        let (_, margem, raio, fonte) = self.medidas();
        let texto = pintor.layout_no_wrap(self.texto.to_owned(), fonte, Color32::WHITE).size().x;
        margem * 2.0 + texto + if self.ponto { raio * 2.0 + 7.0 } else { 0.0 }
    }

    pub fn pintar(&self, pintor: &egui::Painter, pos: Pos2) -> Rect {
        let p = cores();
        let (altura, margem, raio, fonte) = self.medidas();
        let rect = Rect::from_min_size(pos, vec2(self.largura(pintor), altura));
        if self.ponto {
            pintor.rect_filled(rect, CornerRadius::same((altura / 2.0) as u8), fundo_tingido(p, self.cor, claro()));
            let centro = pos2(rect.left() + margem + raio, rect.center().y);
            if self.cheio {
                pintor.circle_filled(centro, raio, self.cor);
            } else {
                pintor.circle_stroke(centro, raio - 0.75, Stroke::new(1.5, self.cor));
            }
        } else {
            pintor.rect(rect, CornerRadius::same((altura / 2.0) as u8), p.superficie_alta, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
        }
        let x = rect.left() + margem + if self.ponto { raio * 2.0 + 7.0 } else { 0.0 };
        let galeria = pintor.layout_no_wrap(self.texto.to_owned(), fonte, p.texto);
        pintor.galley(pos2(x, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
        rect
    }
}

/// Um número grande com o rótulo embaixo (e a marca do estado antes do rótulo).
/// A mesma peça na Daily, na Sprint, na capa e no slide final.
pub fn metrica(ui: &mut egui::Ui, valor: &str, rotulo: &str, ponto: Option<(Color32, Marca)>, tamanho: f32) -> Response {
    let p = cores();
    let rotulo_tamanho = if tamanho >= 48.0 { 16.0 } else { 13.0 };
    let pintor = ui.painter();
    let g_valor = pintor.layout_no_wrap(valor.to_owned(), forte(tamanho), p.texto);
    let g_rotulo = pintor.layout_no_wrap(rotulo.to_owned(), FontId::proportional(rotulo_tamanho), p.suave);
    let recuo = if ponto.is_some() { 14.0 } else { 0.0 };
    let largura = g_valor.size().x.max(g_rotulo.size().x + recuo);
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, g_valor.size().y + 4.0 + g_rotulo.size().y), Sense::hover());
    let pintor = ui.painter();
    pintor.galley(rect.min, g_valor.clone(), p.texto);
    let y = rect.top() + g_valor.size().y + 4.0;
    if let Some((cor, forma)) = ponto {
        marca(pintor, pos2(rect.left() + 4.0, y + g_rotulo.size().y / 2.0), 4.5, cor, forma);
    }
    pintor.galley(pos2(rect.left() + recuo, y), g_rotulo, p.suave);
    resposta
}

/// Filtro de liga e desliga: o desenho do `chip`, sem a seta (que quer dizer menu).
pub fn chip_alternar(ui: &mut egui::Ui, rotulo: &str, ativo: bool) -> Response {
    let p = cores();
    let fonte = if ativo { forte(13.0) } else { FontId::proportional(13.0) };
    let galeria = ui.painter().layout_no_wrap(rotulo.to_owned(), fonte, p.texto);
    // A largura é a do texto em negrito nos dois estados: ligar não empurra os vizinhos.
    let largura = ui.painter().layout_no_wrap(rotulo.to_owned(), forte(13.0), p.texto).size().x;
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura + 24.0, ALTURA_CONTROLE), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fundo = cor_animada(ui, resposta.id.with("mouse"), resposta.hovered(), p.superficie_alta, p.realce);
    let ligado = transicao(ui, resposta.id.with("ligado"), ativo);
    let fundo = fundo.lerp_to_gamma(misturar(p.superficie_alta, p.destaque, if claro() { 0.12 } else { 0.18 }), ligado);
    let borda = p.borda.lerp_to_gamma(misturar(p.superficie_alta, p.destaque, 0.6), ligado);
    ui.painter().rect(rect, CornerRadius::same(RAIO_CONTROLE), fundo, Stroke::new(1.0, borda), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, p.texto);
    resposta
}

/// Uma tecla desenhada (no painel de atalhos e nas dicas).
pub fn tecla(ui: &mut egui::Ui, texto: &str) -> Response {
    let p = cores();
    // Uma letra sozinha vai na fonte do texto: o "O" na monoespaçada parece zero.
    let letra = texto.chars().count() == 1 && texto.chars().all(char::is_alphabetic);
    let fonte = if letra { forte(12.5) } else { FontId::monospace(12.5) };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), fonte, p.texto);
    let (rect, resposta) = ui.allocate_exact_size(vec2((galeria.size().x + 16.0).max(22.0), 22.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(RAIO_ETIQUETA), p.superficie, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, p.texto);
    resposta
}

/// Seção que abre e fecha ("Texto da daily", "Galeria"): seta e título, fundo
/// só ao passar o mouse. Devolve se foi clicada (e já troca `aberta`).
pub fn secao_recolhivel(ui: &mut egui::Ui, titulo: &str, aberta: &mut bool) -> Response {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(titulo.to_owned(), forte(13.5), p.texto);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 40.0, 32.0), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    fundo_ao_passar(ui, &resposta, rect, RAIO_CONTROLE, true);
    let centro = pos2(rect.left() + 14.0, rect.center().y);
    let pontos = if *aberta {
        vec![centro + vec2(-3.5, -1.5), centro + vec2(3.5, -1.5), centro + vec2(0.0, 2.5)]
    } else {
        vec![centro + vec2(-1.5, -3.5), centro + vec2(-1.5, 3.5), centro + vec2(2.5, 0.0)]
    };
    ui.painter().add(Shape::convex_polygon(pontos, p.suave, Stroke::NONE));
    ui.painter().galley(pos2(rect.left() + 28.0, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
    if resposta.clicked() {
        *aberta = !*aberta;
    }
    resposta
}

/// Bloco parado do estado "carregando" (desenhado uma vez, sem animação).
pub fn esqueleto(pintor: &egui::Painter, rect: Rect, raio: u8) {
    pintor.rect_filled(rect, CornerRadius::same(raio), cores().superficie);
}

/// Campo de várias linhas, com a moldura do `campo` (e borda de destaque com foco).
pub fn campo_multilinha(ui: &mut egui::Ui, texto: &mut String, linhas: usize, altura_maxima: f32, id: egui::Id, so_leitura: bool) -> Response {
    campo_multilinha_com(ui, texto, linhas, altura_maxima, id, so_leitura, FontId::proportional(13.5))
}

/// O mesmo campo, com a fonte escolhida (a nota do slide é de 18 px).
pub fn campo_multilinha_com(
    ui: &mut egui::Ui,
    texto: &mut String,
    linhas: usize,
    altura_maxima: f32,
    id: egui::Id,
    so_leitura: bool,
    fonte: FontId,
) -> Response {
    campo_multilinha_base(ui, texto, linhas, altura_maxima, id, so_leitura, fonte, Some(egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Enter)))
}

/// Campo de uma mensagem curta para o agente ("Pedir ao agente"): Shift+Enter
/// quebra a linha; o Enter fica para quem mostra o campo enviar (veja `teclas`).
pub fn campo_mensagem(ui: &mut egui::Ui, texto: &mut String, linhas: usize, altura_maxima: f32, id: egui::Id, so_leitura: bool) -> Response {
    campo_multilinha_base(ui, texto, linhas, altura_maxima, id, so_leitura, FontId::proportional(13.5), Some(crate::teclas::quebra_de_linha()))
}

#[allow(clippy::too_many_arguments)]
fn campo_multilinha_base(
    ui: &mut egui::Ui,
    texto: &mut String,
    linhas: usize,
    altura_maxima: f32,
    id: egui::Id,
    so_leitura: bool,
    fonte: FontId,
    quebra: Option<egui::KeyboardShortcut>,
) -> Response {
    let p = cores();
    let com_foco = ui.memory(|m| m.has_focus(id));
    let largura = ui.available_width();
    egui::Frame::new()
        .fill(fundo_campo(p, so_leitura))
        .stroke(if com_foco { Stroke::new(1.5, p.destaque) } else { Stroke::new(1.0, p.borda) })
        .corner_radius(CornerRadius::same(RAIO_CONTROLE))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(altura_maxima)
                .id_salt(id.with("rolagem"))
                .show(ui, |ui| {
                    let cor = if so_leitura { p.suave } else { p.texto };
                    ui.add(
                        egui::TextEdit::multiline(texto)
                            .id(id)
                            .frame(egui::Frame::NONE)
                            .desired_rows(linhas)
                            .desired_width(largura - 22.0)
                            .font(fonte)
                            .text_color(cor)
                            .return_key(quebra)
                            .interactive(!so_leitura),
                    )
                })
                .inner
        })
        .inner
}

/// Caixa de marcar da Colmeia: um quadrado de verdade (o checkbox do egui,
/// com o raio dos controles, vira um círculo e lembra uma escolha exclusiva).
pub fn caixa_marcar(ui: &mut egui::Ui, texto: &str, marcada: &mut bool) -> Response {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.5), p.texto);
    let (rect, mut resposta) = ui.allocate_exact_size(vec2(16.0 + 8.0 + galeria.size().x, 24.0_f32.max(galeria.size().y)), Sense::click());
    if resposta.clicked() {
        *marcada = !*marcada;
        resposta.mark_changed();
    }
    let caixa = Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(16.0, 16.0));
    let raio = CornerRadius::same(4);
    if *marcada {
        ui.painter().rect_filled(caixa, raio, p.destaque);
        let cor = if claro() { Color32::WHITE } else { p.fundo };
        let visto = vec![caixa.left_center() + vec2(3.5, 0.5), caixa.center() + vec2(-1.0, 3.5), caixa.right_center() + vec2(-3.5, -3.5)];
        ui.painter().add(Shape::line(visto, Stroke::new(2.0, cor)));
    } else {
        let borda = if resposta.hovered() { p.texto } else { p.suave };
        ui.painter().rect(caixa, raio, p.superficie, Stroke::new(1.5, borda), egui::StrokeKind::Inside);
    }
    ui.painter().galley(pos2(caixa.right() + 8.0, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Texto em até `linhas` linhas, cortado com "…" (U+2026) no fim. Antes do
/// "…" não fica espaço nem vírgula: "paginação…", nunca "paginação, …". É o
/// único jeito de cortar texto na tela, para todo corte terminar igual.
/// `qualquer_ponto`: corta no meio da palavra (linhas de lista); falso corta
/// entre palavras (títulos, notas).
pub fn cortar(pintor: &egui::Painter, texto: &str, formato: egui::TextFormat, largura: f32, linhas: usize, qualquer_ponto: bool) -> Arc<egui::Galley> {
    let montar = |t: String| {
        let mut trabalho = egui::text::LayoutJob::single_section(t, formato.clone());
        trabalho.wrap =
            egui::text::TextWrapping { max_width: largura.max(10.0), max_rows: linhas.max(1), break_anywhere: qualquer_ponto, overflow_character: Some('…') };
        pintor.layout_job(trabalho)
    };
    let galeria = montar(texto.to_owned());
    if !galeria.elided {
        return galeria;
    }
    // O que coube, sem o "…" e sem espaço ou pontuação no fim.
    let mut coube = String::new();
    for linha in &galeria.rows {
        coube.extend(linha.glyphs.iter().map(|g| g.chr));
        if linha.ends_with_newline {
            coube.push('\n');
        }
    }
    // Tudo junto: o "…" do egui pode vir antes de uma quebra de linha, e o
    // texto antes dele pode terminar em ponto (saía "texto.……").
    let limpo = coube.trim_end_matches(|c: char| c.is_whitespace() || "…,;:·-–.".contains(c));
    let mut galeria = montar(format!("{limpo}…"));
    // O texto refeito é do mesmo tamanho ou menor: cabe; o "elided" segue valendo.
    Arc::make_mut(&mut galeria).elided = true;
    galeria
}

/// Uma linha em duas partes: o começo pode ser cortado com "…", o fim fica
/// inteiro (a hora, o projeto). `pos` é o canto de cima à esquerda. Diz se cortou.
#[allow(clippy::too_many_arguments)]
pub fn texto_com_fim(pintor: &egui::Painter, pos: Pos2, corta: &str, fim: &str, fonte: FontId, cor: Color32, cor_fim: Color32, largura: f32) -> bool {
    let galeria_fim = pintor.layout_no_wrap(fim.to_owned(), fonte.clone(), cor_fim);
    let galeria = cortar(pintor, corta, egui::TextFormat::simple(fonte, cor), (largura - galeria_fim.size().x).max(24.0), 1, true);
    let cortou = galeria.elided;
    let x_fim = pos.x + galeria.size().x;
    pintor.galley(pos, galeria, cor);
    pintor.galley(pos2(x_fim, pos.y), galeria_fim, cor_fim);
    cortou
}

/// Uma linha cortada pelo começo, com "…" na frente: para o fim de um caminho
/// ou do prompt, onde o que importa está à direita.
pub fn texto_sem_inicio(pintor: &egui::Painter, pos: Pos2, texto: &str, fonte: FontId, cor: Color32, largura: f32) {
    let caber = |t: &str| pintor.layout_no_wrap(t.to_owned(), fonte.clone(), cor).size().x <= largura;
    if caber(texto) {
        pintor.text(pos, egui::Align2::LEFT_TOP, texto, fonte, cor);
        return;
    }
    // Busca binária pelo menor corte do começo que faz "…" + resto caber.
    let inicios: Vec<usize> = texto.char_indices().map(|(i, _)| i).collect();
    let (mut baixo, mut alto) = (0, inicios.len());
    while baixo < alto {
        let meio = (baixo + alto) / 2;
        if caber(&format!("…{}", &texto[inicios[meio]..])) {
            alto = meio;
        } else {
            baixo = meio + 1;
        }
    }
    let resto = inicios.get(baixo).map_or("", |&i| &texto[i..]);
    pintor.text(pos, egui::Align2::LEFT_TOP, format!("…{resto}"), fonte, cor);
}

/// Item de menu com o atalho alinhado à direita e a opção de ficar inativo
/// (sem fundo ao passar o mouse e sem clique).
pub fn opcao_menu_com(ui: &mut egui::Ui, texto: &str, atalho: Option<&str>, ativa: bool) -> bool {
    let p = cores();
    let cor = if ativa { p.texto } else { p.suave };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), cor);
    let atalho = atalho.map(|a| ui.painter().layout_no_wrap(a.to_owned(), FontId::proportional(11.5), p.suave));
    let largura = (galeria.size().x + atalho.as_ref().map_or(0.0, |a| a.size().x + 24.0) + 36.0).max(ui.min_rect().width());
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, ALTURA_MENU), if ativa { Sense::click() } else { Sense::hover() });
    fundo_ao_passar(ui, &resposta, rect, RAIO_ETIQUETA, ativa);
    ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - galeria.size().y / 2.0), galeria, cor);
    if let Some(a) = atalho {
        ui.painter().galley(pos2(rect.right() - 12.0 - a.size().x, rect.center().y - a.size().y / 2.0), a, p.suave);
    }
    ativa && resposta.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Item de menu que abre outro menu ao lado, no mesmo desenho das opções
/// (a seta à direita diz que tem mais).
pub fn submenu<R>(ui: &mut egui::Ui, texto: &str, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let p = cores();
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), FontId::proportional(13.0), p.texto);
    let largura = (galeria.size().x + 60.0).max(ui.min_rect().width());
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, ALTURA_MENU), Sense::click());
    fundo_ao_passar(ui, &resposta, rect, RAIO_ETIQUETA, true);
    ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - galeria.size().y / 2.0), galeria, p.texto);
    let c = pos2(rect.right() - 16.0, rect.center().y);
    ui.painter().add(Shape::convex_polygon(vec![c + vec2(-2.5, -4.0), c + vec2(2.5, 0.0), c + vec2(-2.5, 4.0)], p.suave, Stroke::NONE));
    egui::containers::menu::SubMenu::new().show(ui, &resposta, conteudo).map(|r| r.inner)
}

/// Tipo do aviso do rodapé: muda a borda e o ponto.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TipoAviso {
    Neutro,
    Alerta,
    Erro,
}

/// Desenha o aviso do rodapé ancorado em `ancora` (centro de baixo) e diz se a
/// ação dele foi clicada.
/// O que a pessoa fez no aviso do rodapé.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CliqueAviso {
    Nada,
    Acao,
    Fechar,
}

/// Aviso do rodapé. `fechavel` põe um × no fim (os avisos que ficam até a
/// pessoa ver).
pub fn aviso(ctx: &egui::Context, ancora: Pos2, tipo: TipoAviso, texto: &str, acao: Option<&str>, fechavel: bool) -> CliqueAviso {
    let p = cores();
    let (borda, ponto) = match tipo {
        TipoAviso::Neutro => (Stroke::new(1.0, p.borda), None),
        TipoAviso::Alerta => (Stroke::new(1.0, p.alerta.gamma_multiply(0.6)), Some(p.alerta)),
        TipoAviso::Erro => (Stroke::new(1.0, p.erro), Some(p.erro)),
    };
    let mut clicou = CliqueAviso::Nada;
    egui::Area::new(egui::Id::new("aviso-rodape")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(ancora).show(ctx, |ui| {
        egui::Frame::new()
            .fill(p.superficie_alta)
            .stroke(borda)
            .corner_radius(CornerRadius::same(RAIO_CARTAO))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .shadow(sombra(12, 32))
            .show(ui, |ui| {
                ui.set_max_width(560.0);
                ui.horizontal(|ui| {
                    // A altura do botão reservada antes do texto: tudo no mesmo eixo.
                    if acao.is_some() {
                        ui.set_min_height(32.0);
                    }
                    if let Some(cor) = ponto {
                        let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, cor);
                    }
                    ui.label(RichText::new(texto).color(p.texto).size(13.5));
                    // A ação é um link na cor de destaque: o aviso fica leve.
                    if let Some(a) = acao {
                        ui.add_space(12.0);
                        let r = ui
                            .add(egui::Label::new(RichText::new(a).color(p.destaque).strong().size(13.5)).sense(Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.hovered() {
                            ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(1.0, p.destaque));
                        }
                        if r.clicked() {
                            clicou = CliqueAviso::Acao;
                        }
                    }
                    if fechavel {
                        ui.add_space(4.0);
                        if botao_icone(ui, Icone::Fechar, 24.0).on_hover_text("Fechar o aviso").clicked() {
                            clicou = CliqueAviso::Fechar;
                        }
                    }
                });
            });
    });
    clicou
}

/// Sombra das peças que flutuam (avisos, cartão de fim, pílula).
pub fn sombra(deslocamento: i8, borrao: u8) -> egui::Shadow {
    egui::Shadow { offset: [0, deslocamento], blur: borrao, spread: 0, color: Color32::from_black_alpha(if claro() { 40 } else { 90 }) }
}

// Lousa: as cores fixas do papel das notas e do bloco de código, e a malha
// de pontos do quadro infinito.

/// As seis cores da nota: a chave do núcleo, o nome da dica e a base pastel
/// (no Claro e no Leitura; no Escuro ela se mistura 16% ao fundo, para não
/// ofuscar a tela escura nem o telão).
pub const NOTA_BASE: [(&str, &str, u32); 6] = [
    ("amarelo", "Amarelo", 0xfbefa6),
    ("azul", "Azul", 0xcfe3fb),
    ("verde", "Verde", 0xd3efd3),
    ("rosa", "Rosa", 0xf9d6dc),
    ("lilas", "Lilás", 0xe3d9f7),
    ("cinza", "Cinza", 0xe3e6eb),
];

/// As cores de uma nota: o papel, a tinta (sempre escura), o secundário
/// (título, marcador, contador), a linha (borda, tabela) e o recuo (faixa do
/// título, cabeçalho da tabela, código dentro da nota).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoresNota {
    pub fundo: Color32,
    pub tinta: Color32,
    pub secundaria: Color32,
    pub linha: Color32,
    pub recuo: Color32,
}

/// As cores da nota no tema atual.
pub fn cor_nota(chave: &str) -> CoresNota {
    cor_nota_em(ATUAL.load(Ordering::Relaxed), chave)
}

fn cor_nota_em(tema: u8, chave: &str) -> CoresNota {
    let base = rgb(NOTA_BASE.iter().find(|(c, _, _)| *c == chave).map_or(NOTA_BASE[0].2, |(_, _, v)| *v));
    let fundo = if tema == 0 { misturar(base, ESCURO.fundo, 0.16) } else { base };
    let tinta = if tema == 2 { LEITURA.texto } else { CLARO.texto };
    CoresNota { fundo, tinta, secundaria: misturar(tinta, fundo, 0.26), linha: misturar(fundo, tinta, 0.18), recuo: misturar(fundo, tinta, 0.07) }
}

/// A borda da bolinha de cor (barra da seleção, menu): a cor da nota puxada
/// para a tinta, para as bolinhas claras não sumirem no painel dos temas claros.
pub fn borda_da_bolinha(c: &CoresNota) -> Color32 {
    misturar(c.fundo, c.tinta, 0.3)
}

/// O bloco de código da lousa: sempre escuro, a cara de "trecho de terminal".
pub struct CoresCodigo {
    pub fundo: Color32,
    pub texto: Color32,
    pub suave: Color32,
    pub borda: Color32,
}

pub const CODIGO: CoresCodigo = CoresCodigo { fundo: ESCURO.superficie_alta, texto: ESCURO.terminal_texto, suave: ESCURO.suave, borda: ESCURO.realce };

/// A malha de pontos da lousa, presa ao quadro (anda com a vista). Refeita só
/// quando a câmera, a área ou o tema mudam: parada, não custa nada.
#[derive(Default)]
pub struct Grade {
    feita_para: Option<(Rect, [i32; 3], Color32)>,
    malha: Option<Arc<Mesh>>,
}

impl Grade {
    /// `origem`: o ponto do quadro no canto da área; `zoom`: a escala.
    pub fn desenhar(&mut self, pintor: &egui::Painter, area: Rect, origem: Pos2, zoom: f32) {
        let cor = cores().favo;
        // Pontos a cada 24 do quadro; entre 25% e 50%, a cada 96; abaixo de 25%, nenhum.
        let passo = if zoom >= 0.5 {
            24.0
        } else if zoom >= 0.25 {
            96.0
        } else {
            return;
        };
        let na_tela = passo * zoom;
        let fase = vec2((-origem.x).rem_euclid(passo) * zoom, (-origem.y).rem_euclid(passo) * zoom);
        let chave = [(zoom * 1000.0) as i32, (fase.x * 4.0) as i32, (fase.y * 4.0) as i32];
        if self.feita_para != Some((area, chave, cor)) {
            let mut malha = Mesh::default();
            let mut y = area.top() + fase.y;
            while y <= area.bottom() {
                let mut x = area.left() + fase.x;
                while x <= area.right() {
                    malha.add_colored_rect(Rect::from_center_size(pos2(x, y), vec2(2.0, 2.0)), cor);
                    x += na_tela;
                }
                y += na_tela;
            }
            self.malha = Some(Arc::new(malha));
            self.feita_para = Some((area, chave, cor));
        }
        if let Some(malha) = &self.malha {
            pintor.add(Shape::Mesh(malha.clone()));
        }
    }
}

/// O fundo que a pessoa escolheu em Aparência: a força do favo e os
/// cartões sólidos. Fica na pasta de dados (arquivo `fundo`), como a
/// largura da lateral; vale para todos os temas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ForcaFavo {
    Liso,
    Suave,
    Medio,
    Forte,
}

impl ForcaFavo {
    pub const TODAS: [ForcaFavo; 4] = [ForcaFavo::Liso, ForcaFavo::Suave, ForcaFavo::Medio, ForcaFavo::Forte];

    pub fn nome(self) -> &'static str {
        match self {
            ForcaFavo::Liso => "Liso, sem favo",
            ForcaFavo::Suave => "Favo suave",
            ForcaFavo::Medio => "Favo médio",
            ForcaFavo::Forte => "Favo forte",
        }
    }

    /// O nome no seletor do leitor.
    pub fn curto(self) -> &'static str {
        match self {
            ForcaFavo::Liso => "Liso",
            ForcaFavo::Suave => "Suave",
            ForcaFavo::Medio => "Médio",
            ForcaFavo::Forte => "Forte",
        }
    }

    fn chave(self) -> &'static str {
        match self {
            ForcaFavo::Liso => "liso",
            ForcaFavo::Suave => "suave",
            ForcaFavo::Medio => "medio",
            ForcaFavo::Forte => "forte",
        }
    }

    /// Quanto da cor do favo do tema entra (o médio é a cor do tema).
    fn fator(self) -> f32 {
        match self {
            ForcaFavo::Liso => 0.0,
            ForcaFavo::Suave => 0.5,
            ForcaFavo::Medio => 1.0,
            ForcaFavo::Forte => 1.7,
        }
    }
}

static FORCA_FAVO: AtomicU8 = AtomicU8::new(2);
static CARTOES_SOLIDOS: AtomicBool = AtomicBool::new(false);

pub fn forca_do_favo() -> ForcaFavo {
    ForcaFavo::TODAS[(FORCA_FAVO.load(Ordering::Relaxed) as usize).min(3)]
}

/// Cartões sólidos: o favo fica só no fundo, nunca por trás das letras.
pub fn cartoes_solidos() -> bool {
    CARTOES_SOLIDOS.load(Ordering::Relaxed)
}

/// Troca o fundo e grava a escolha.
pub fn definir_fundo(forca: ForcaFavo, solidos: bool) {
    FORCA_FAVO.store(ForcaFavo::TODAS.iter().position(|f| *f == forca).unwrap_or(2) as u8, Ordering::Relaxed);
    CARTOES_SOLIDOS.store(solidos, Ordering::Relaxed);
    if cfg!(test) {
        return;
    }
    if let Some(pasta) = crate::lateral::pasta_de_dados() {
        let _ = std::fs::create_dir_all(&pasta);
        let _ = std::fs::write(pasta.join("fundo"), format!("favo {}\ncartoes {}\n", forca.chave(), if solidos { "solidos" } else { "translucidos" }));
    }
}

/// Lê a escolha gravada (uma vez, ao abrir).
pub fn carregar_fundo() {
    if cfg!(test) {
        return;
    }
    let Some(texto) = crate::lateral::pasta_de_dados().and_then(|p| std::fs::read_to_string(p.join("fundo")).ok()) else {
        return;
    };
    let mut forca = ForcaFavo::Medio;
    let mut solidos = false;
    for linha in texto.lines() {
        match linha.split_once(' ') {
            Some(("favo", v)) => forca = ForcaFavo::TODAS.into_iter().find(|f| f.chave() == v.trim()).unwrap_or(ForcaFavo::Medio),
            Some(("cartoes", v)) => solidos = v.trim() == "solidos",
            _ => {}
        }
    }
    FORCA_FAVO.store(ForcaFavo::TODAS.iter().position(|f| *f == forca).unwrap_or(2) as u8, Ordering::Relaxed);
    CARTOES_SOLIDOS.store(solidos, Ordering::Relaxed);
}

/// O fundo de um cartão que fica sobre o favo: translúcido (o favo aparece
/// de leve) ou, com cartões sólidos, a cor cheia dada.
pub fn fundo_de_cartao(translucido: Color32, solido: Color32) -> Color32 {
    if cartoes_solidos() { solido } else { translucido }
}

/// A cor do favo do tema na força escolhida.
fn cor_do_favo() -> Color32 {
    let base = cores().favo;
    let f = forca_do_favo().fator();
    let canal = |c: u8| (c as f32 * f).round().min(255.0) as u8;
    Color32::from_rgba_premultiplied(canal(base.r()), canal(base.g()), canal(base.b()), canal(base.a()))
}

/// Fundo em favo de mel, calculado uma vez por tamanho e tema e reaproveitado
/// em todo quadro: desenhar a malha pronta não custa quase nada.
#[derive(Default)]
pub struct Favo {
    feito_para: Option<(Rect, Color32)>,
    malha: Option<Arc<Mesh>>,
}

impl Favo {
    pub fn desenhar(&mut self, pintor: &egui::Painter, area: Rect) {
        let cor = cor_do_favo();
        if cor.a() == 0 {
            return;
        }
        if self.feito_para != Some((area, cor)) {
            self.malha = Some(Arc::new(malha_favo(area, cor)));
            self.feito_para = Some((area, cor));
        }
        if let Some(malha) = &self.malha {
            pintor.add(Shape::Mesh(malha.clone()));
        }
    }
}

/// Raio do cartão principal e a distância dele até a borda da janela.
pub const RAIO_MOLDURA: u8 = 12;
pub const MARGEM_MOLDURA: f32 = 8.0;

/// Fundo da janela: gradiente de 35° em três pontos com o brilho do destaque
/// no canto de baixo à esquerda, numa malha de vértices só (o egui interpola
/// as cores entre eles). Refeita só quando o tamanho ou o tema mudam.
#[derive(Default)]
pub struct Gradiente {
    feito_para: Option<(Rect, u8)>,
    malha: Option<Arc<Mesh>>,
}

impl Gradiente {
    pub fn desenhar(&mut self, pintor: &egui::Painter, area: Rect) {
        let tema = ATUAL.load(Ordering::Relaxed);
        if self.feito_para != Some((area, tema)) {
            self.malha = Some(Arc::new(malha_gradiente(area, cores())));
            self.feito_para = Some((area, tema));
        }
        if let Some(malha) = &self.malha {
            pintor.add(Shape::Mesh(malha.clone()));
        }
    }
}

/// A cor do gradiente num ponto da janela: a posição ao longo do eixo de 35°
/// (paradas em 0, 42% e 100%) e, por cima, o brilho que some a 70% da elipse.
fn cor_do_gradiente(p: &Paleta, area: Rect, ponto: Pos2) -> Color32 {
    let eixo = vec2(35.0_f32.to_radians().sin(), -35.0_f32.to_radians().cos());
    let comprimento = area.width() * eixo.x.abs() + area.height() * eixo.y.abs();
    let t = ((ponto - area.center()).dot(eixo) / comprimento + 0.5).clamp(0.0, 1.0);
    let [a, b, c] = p.gradiente;
    let base = if t < 0.42 { misturar(a, b, t / 0.42) } else { misturar(b, c, (t - 0.42) / 0.58) };
    let d = (ponto - area.left_bottom()) / vec2(630.0, 364.0);
    let forca = (1.0 - d.length()).max(0.0);
    let brilho = p.brilho.to_srgba_unmultiplied();
    let alfa = brilho[3] as f32 / 255.0 * forca * forca * (3.0 - 2.0 * forca);
    misturar(base, Color32::from_rgb(brilho[0], brilho[1], brilho[2]), alfa)
}

fn malha_gradiente(area: Rect, p: &Paleta) -> Mesh {
    // Uma grade de 40 px basta: a cor muda devagar e o egui interpola no meio.
    let colunas = (area.width() / 40.0).ceil().max(1.0) as u32;
    let linhas = (area.height() / 40.0).ceil().max(1.0) as u32;
    let mut malha = Mesh::default();
    for l in 0..=linhas {
        for c in 0..=colunas {
            let ponto = area.min + vec2(area.width() * c as f32 / colunas as f32, area.height() * l as f32 / linhas as f32);
            malha.colored_vertex(ponto, cor_do_gradiente(p, area, ponto));
        }
    }
    for l in 0..linhas {
        for c in 0..colunas {
            let i = l * (colunas + 1) + c;
            malha.add_triangle(i, i + 1, i + colunas + 1);
            malha.add_triangle(i + 1, i + colunas + 2, i + colunas + 1);
        }
    }
    malha
}

/// A cor de etiqueta de um nome (o quadrado do workspace): sai do próprio
/// nome, sem gravar nada, e é a mesma em toda abertura e nos quatro temas.
pub fn cor_do_nome(nome: &str) -> Color32 {
    // FNV-1a: estável entre versões, ao contrário do hasher padrão.
    let hash = nome.bytes().fold(0x811c9dc5_u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193));
    let etiquetas = &cores().etiquetas;
    etiquetas[hash as usize % etiquetas.len()]
}

/// Fundo da barra lateral: o trilho a 70%, o gradiente aparece de leve por
/// baixo e o `suave` continua acima de 4,5:1 até no canto do brilho.
pub fn fundo_lateral(p: &Paleta) -> Color32 {
    p.trilho.gamma_multiply(OPACIDADE_TRILHO)
}

const OPACIDADE_TRILHO: f32 = 0.7;

/// O item escolhido (ou sob o mouse) na barra lateral. Nos temas claros o
/// `realce` tem quase a cor do trilho e sumiria: lá o item vira papel claro.
pub fn realce_lateral(p: &Paleta) -> Color32 {
    if claro() { p.superficie_alta } else { p.realce }
}

/// Onde fica o cartão principal: à direita de `esquerda` (a barra lateral),
/// solto da borda da janela.
pub fn rect_cartao_principal(janela: Rect, esquerda: f32) -> Rect {
    Rect::from_min_max(pos2(janela.left() + esquerda, janela.top() + MARGEM_MOLDURA), janela.max - vec2(MARGEM_MOLDURA, MARGEM_MOLDURA))
}

/// O cartão do conteúdo: sombra longa e fraca, borda suave e o fio de luz no topo.
pub fn cartao_principal(pintor: &egui::Painter, rect: Rect) {
    cartao_solto(pintor, rect, cores().fundo);
}

/// O painel da barra lateral encaixado no cartão do conteúdo: a parte
/// esquerda dele, com os cantos de fora curvos como os do cartão, os de
/// dentro retos, e o fio da borda à direita separando os dois.
pub fn painel_encaixado(pintor: &egui::Painter, rect: Rect, fundo: Color32) {
    let p = cores();
    let raio = CornerRadius { nw: RAIO_MOLDURA, sw: RAIO_MOLDURA, ne: 0, se: 0 };
    pintor.rect(rect, raio, fundo, Stroke::new(1.0, misturar(p.borda, fundo, 0.2)), egui::StrokeKind::Inside);
    pintor.vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, p.borda));
    let curva = RAIO_MOLDURA as f32;
    pintor.hline((rect.left() + curva)..=rect.right(), rect.top() + 1.5, Stroke::new(1.0, p.luz));
}

/// Um cartão solto sobre o gradiente (o do conteúdo, o painel da barra
/// lateral): a sombra longa, a borda suave e o fio de luz no topo.
pub fn cartao_solto(pintor: &egui::Painter, rect: Rect, fundo: Color32) {
    let p = cores();
    let raio = CornerRadius::same(RAIO_MOLDURA);
    pintor.add(egui::Shadow { offset: [0, 18], blur: 40, spread: 0, color: p.sombra }.as_shape(rect, raio));
    pintor.rect(rect, raio, fundo, Stroke::new(1.0, misturar(p.borda, fundo, 0.2)), egui::StrokeKind::Inside);
    let curva = RAIO_MOLDURA as f32;
    pintor.hline((rect.left() + curva)..=(rect.right() - curva), rect.top() + 1.5, Stroke::new(1.0, p.luz));
}

fn malha_favo(area: Rect, cor: Color32) -> Mesh {
    let raio = 26.0;
    let largura = 3.0_f32.sqrt() * raio;
    let passo_y = 1.5 * raio;
    let mut malha = Mesh::default();
    let vertice = |c: Pos2, i: usize| {
        let angulo = std::f32::consts::PI / 180.0 * (60.0 * i as f32 - 90.0);
        c + vec2(angulo.cos() * raio, angulo.sin() * raio)
    };
    let linhas = (area.height() / passo_y) as i32 + 2;
    let colunas = (area.width() / largura) as i32 + 2;
    for l in -1..linhas {
        for c in -1..colunas {
            let deslocamento = if l.rem_euclid(2) == 1 { largura / 2.0 } else { 0.0 };
            let centro = pos2(area.left() + c as f32 * largura + deslocamento, area.top() + l as f32 * passo_y);
            // Três lados por célula bastam: os outros três são das vizinhas,
            // e assim nenhuma linha é desenhada duas vezes.
            for i in 0..3 {
                linha_suave(&mut malha, vertice(centro, i), vertice(centro, i + 1), 1.0, cor);
            }
        }
    }
    malha
}

/// Linha com borda suavizada (1 px que desbota até transparente), em triângulos.
fn linha_suave(malha: &mut Mesh, a: Pos2, b: Pos2, espessura: f32, cor: Color32) {
    let direcao = (b - a).normalized();
    let normal = vec2(-direcao.y, direcao.x);
    let (miolo, borda) = (normal * espessura / 2.0, normal * (espessura / 2.0 + 1.0));
    let base = malha.vertices.len() as u32;
    let transparente = Color32::TRANSPARENT;
    for (ponto, deslocamento, c) in [
        (a, -borda, transparente),
        (a, -miolo, cor),
        (a, miolo, cor),
        (a, borda, transparente),
        (b, -borda, transparente),
        (b, -miolo, cor),
        (b, miolo, cor),
        (b, borda, transparente),
    ] {
        malha.colored_vertex(ponto + deslocamento, c);
    }
    for i in 0..3 {
        malha.add_triangle(base + i, base + i + 1, base + i + 4);
        malha.add_triangle(base + i + 1, base + i + 5, base + i + 4);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cor_fraca_no_claro_ganha_contraste_no_mesmo_tom() {
        let fundo = CLARO.terminal_fundo;
        // O azul-claro e o cinza-claro que o Claude Code usa no tema escuro.
        for fraca in [rgb(0xb1b9f9), rgb(0x999999), rgb(0xffc107), rgb(0xf5f5f5)] {
            let c = legivel(fraca, fundo, CLARO.terminal_texto, 4.5);
            assert!(contraste(c, fundo) >= 4.5, "{fraca:?} -> {c:?}");
        }
        // O azul continua mais azul que vermelho.
        let azul = legivel(rgb(0xb1b9f9), fundo, CLARO.terminal_texto, 4.5);
        assert!(azul.b() > azul.r());
        // Cor que já se lê fica como está.
        assert_eq!(legivel(CLARO.ansi[4], fundo, CLARO.terminal_texto, 4.5), CLARO.ansi[4]);
        assert_eq!(legivel(ESCURO.terminal_texto, ESCURO.terminal_fundo, ESCURO.terminal_texto, 4.5), ESCURO.terminal_texto);
    }

    #[test]
    fn claro_tem_camadas_e_texto_legivel() {
        assert!(contraste(CLARO.suave, CLARO.fundo) >= 4.5);
        assert!(contraste(CLARO.suave, CLARO.superficie_alta) >= 4.5);
        assert!(contraste(CLARO.borda, CLARO.superficie_alta) >= 1.3);
        assert!(luminancia(CLARO.janela) < luminancia(CLARO.fundo));
        assert!(luminancia(CLARO.fundo) < luminancia(CLARO.superficie_alta));
        assert!(luminancia(CLARO.fundo) < luminancia(CLARO.superficie));
        assert!(contraste(CLARO.alerta, CLARO.superficie_alta) >= 4.5);
        for c in CLARO.ansi.iter().filter(|c| **c != CLARO.ansi[7] && **c != CLARO.ansi[8]) {
            assert!(contraste(*c, CLARO.terminal_fundo) >= 4.5, "{c:?}");
        }
    }

    const TEMAS: [(&str, &Paleta); 4] = [("escuro", &ESCURO), ("fosco", &FOSCO), ("claro", &CLARO), ("leitura", &LEITURA)];

    #[test]
    fn temas_vao_e_voltam_pela_chave_do_perfil() {
        for e in Escolha::TODAS {
            assert_eq!(Escolha::da_chave(e.chave()), e);
        }
        assert_eq!(Escolha::da_chave("sistema"), Escolha::Escuro);
    }

    /// Contraste WCAG entre duas cores (1 a 21).
    fn contraste(a: Color32, b: Color32) -> f32 {
        let canal = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let luz = |c: Color32| 0.2126 * canal(c.r()) + 0.7152 * canal(c.g()) + 0.0722 * canal(c.b());
        let (x, y) = (luz(a), luz(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn textos_de_estado_sao_legiveis_nos_cartoes() {
        // Os estados aparecem em texto de 12 px sobre os cartões: pelo menos 4,5:1.
        for (nome, p) in TEMAS {
            for (cor, c) in [("ok", p.ok), ("alerta", p.alerta), ("erro", p.erro), ("suave", p.suave)] {
                let r = contraste(c, p.superficie_alta);
                assert!(r >= 4.5, "{cor} no tema {nome}: {r:.2}");
            }
        }
    }

    #[test]
    fn link_e_legivel_sobre_o_fundo_e_os_cartoes() {
        // O link não ganha fundo de realce ao passar o mouse: sobre o realce
        // ele ficaria abaixo de 4,5:1 nos temas claros.
        for (nome, p) in TEMAS {
            for (onde, fundo) in [("fundo", p.fundo), ("superficie_alta", p.superficie_alta)] {
                let r = contraste(p.destaque, fundo);
                assert!(r >= 4.5, "link sobre {onde} no tema {nome}: {r:.2}");
            }
            // O cabeçalho do workspace na lateral vai para `texto` com o mouse em cima.
            assert!(contraste(p.texto, p.realce) >= 4.5, "texto sobre o realce no tema {nome}");
        }
    }

    #[test]
    fn suave_e_legivel_sobre_o_fundo_e_os_cartoes() {
        // `suave` (horas, títulos de tarefa removida, rótulos) só vai sobre o
        // fundo e o cartão: sobre `superficie` não passa de 4,5:1 nos claros.
        for (nome, p) in TEMAS {
            for (onde, fundo) in [("fundo", p.fundo), ("superficie_alta", p.superficie_alta)] {
                let r = contraste(p.suave, fundo);
                assert!(r >= 4.5, "suave sobre {onde} no tema {nome}: {r:.2}");
            }
        }
    }

    #[test]
    fn alerta_se_separa_do_destaque_e_do_erro() {
        // Os pontos de "Aguardando você", "Concluídas" e "Com erro" lado a lado:
        // o alerta precisa de matiz própria (mais de 20° de distância).
        let matiz = |c: Color32| {
            let (r, g, b) = (c.r() as f32, c.g() as f32, c.b() as f32);
            let (max, min) = (r.max(g).max(b), r.min(g).min(b));
            let d = (max - min).max(1.0);
            let h = if max == r {
                ((g - b) / d).rem_euclid(6.0)
            } else if max == g {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
            h * 60.0
        };
        for (nome, p) in TEMAS {
            for (outra, c) in [("destaque", p.destaque), ("erro", p.erro)] {
                let distancia = (matiz(p.alerta) - matiz(c)).abs();
                assert!(distancia.min(360.0 - distancia) > 20.0, "alerta e {outra} no tema {nome}: {distancia:.0}°");
            }
        }
        // No leitura o alerta também vai sobre o fundo (capa, números).
        assert!(contraste(LEITURA.alerta, LEITURA.fundo) >= 4.5, "alerta sobre o fundo no tema leitura");
    }

    #[test]
    fn textos_sao_legiveis_em_todas_as_superficies() {
        // Todo texto (texto, suave, destaque e os estados) passa de 4,5:1 sobre o
        // cartão, a superfície, a superfície alta e o realce, nos quatro temas.
        for (nome, p) in TEMAS {
            for (cor, c) in [("texto", p.texto), ("suave", p.suave), ("destaque", p.destaque), ("ok", p.ok), ("alerta", p.alerta), ("erro", p.erro)] {
                for (onde, fundo) in [("cartão", p.fundo), ("superfície", p.superficie), ("superfície alta", p.superficie_alta), ("realce", p.realce)] {
                    if cor == "destaque" && onde == "realce" {
                        continue;
                    }
                    let r = contraste(c, fundo);
                    assert!(r >= 4.5, "{cor} sobre {onde} no tema {nome}: {r:.2}");
                }
            }
        }
    }

    /// A cor opaca de `cima` (translúcida, pré-multiplicada) sobre `baixo`.
    fn sobre(cima: Color32, baixo: Color32) -> Color32 {
        let resto = 1.0 - cima.a() as f32 / 255.0;
        let canal = |c: u8, b: u8| (c as f32 + b as f32 * resto).round().min(255.0) as u8;
        Color32::from_rgb(canal(cima.r(), baixo.r()), canal(cima.g(), baixo.g()), canal(cima.b(), baixo.b()))
    }

    #[test]
    fn barra_lateral_e_legivel_sobre_o_gradiente() {
        // A lateral é o trilho translúcido sobre o gradiente: o suave passa de
        // 4,5:1 em qualquer ponto, até no canto do brilho.
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
        for (nome, p) in TEMAS {
            for x in [0.0, 32.0, 64.0] {
                for y in [0.0, 300.0, 600.0, 900.0] {
                    let fundo = sobre(fundo_lateral(p), cor_do_gradiente(p, area, pos2(x, y)));
                    let r = contraste(p.suave, fundo);
                    assert!(r >= 4.5, "suave na lateral em ({x}, {y}) no tema {nome}: {r:.2}");
                }
            }
        }
    }

    #[test]
    fn inicial_do_workspace_e_legivel_no_quadrado() {
        // O quadrado escolhido é a etiqueta cheia, com a inicial na cor de
        // sobre o destaque (a janela nos escuros, branco nos claros).
        for (nome, p) in TEMAS {
            let letra = if p.texto.r() < 128 { Color32::WHITE } else { p.janela };
            for c in p.etiquetas {
                let r = contraste(letra, c);
                assert!(r >= 4.5, "inicial sobre a etiqueta {c:?} no tema {nome}: {r:.2}");
            }
        }
    }

    #[test]
    fn cor_do_nome_e_estavel() {
        assert_eq!(cor_do_nome("loja-web"), cor_do_nome("loja-web"));
        let cores: std::collections::HashSet<_> =
            ["Clientes", "Meus projetos", "Open source", "Empresa X", "cliente-x"].iter().map(|n| cor_do_nome(n)).collect();
        assert!(cores.len() > 1, "nomes diferentes caem em cores diferentes");
    }

    #[test]
    fn gradiente_vai_do_primeiro_ao_ultimo_ponto() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0));
        for (nome, p) in TEMAS {
            // Longe do brilho, o canto de cima à direita é o último ponto.
            assert_eq!(cor_do_gradiente(p, area, area.right_top()), p.gradiente[2], "tema {nome}");
            let malha = malha_gradiente(area, p);
            assert_eq!(malha.vertices.len(), 26 * 16);
            assert!(malha.indices.iter().all(|&i| (i as usize) < malha.vertices.len()));
        }
    }

    #[test]
    fn corte_termina_com_reticencias_sem_espaco_nem_virgula() {
        let ctx = egui::Context::default();
        let mut fim = String::new();
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            let pintor = ui.painter().clone();
            let formato = egui::TextFormat::simple(FontId::proportional(13.0), Color32::WHITE);
            let largura = pintor.layout_no_wrap("Migrar os filtros da listagem, ".into(), FontId::proportional(13.0), Color32::WHITE).size().x + 4.0;
            let g = cortar(&pintor, "Migrar os filtros da listagem, com paginação e cache", formato, largura, 1, false);
            fim = g.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect();
        });
        saida.textures_delta.clear();
        assert!(fim.ends_with('…') && !fim.ends_with(" …") && !fim.ends_with(",…"), "{fim:?}");
    }

    #[test]
    fn corte_de_linha_que_termina_em_ponto_tem_um_so_reticencias() {
        let ctx = egui::Context::default();
        let mut textos = Vec::new();
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            let pintor = ui.painter().clone();
            let formato = egui::TextFormat::simple(FontId::proportional(13.0), Color32::WHITE);
            for texto in ["Primeira linha da nota.\nSegunda linha.\nTerceira.", "Uma frase que termina em ponto. E continua por mais um bom pedaço de texto"] {
                let g = cortar(&pintor, texto, formato.clone(), 200.0, 1, false);
                textos.push(g.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect::<String>());
            }
        });
        saida.textures_delta.clear();
        for fim in textos {
            assert!(fim.ends_with('…') && !fim.ends_with(".…") && !fim.ends_with("……"), "{fim:?}");
        }
    }

    #[test]
    fn faixas_tingidas_sao_opacas_e_legiveis() {
        // A faixa "Núcleo desconectado" (alerta) e a de núcleo antigo (erro):
        // texto do tema sobre o fundo tingido, pelo menos 4,5:1.
        for (nome, p, eh_claro) in TEMAS.map(|(nome, p)| (nome, p, matches!(nome, "claro" | "leitura"))) {
            for (cor, c) in [("alerta", p.alerta), ("erro", p.erro)] {
                let fundo = fundo_tingido(p, c, eh_claro);
                assert_eq!(fundo.a(), 255, "faixa de {cor} no tema {nome} não é opaca");
                let r = contraste(p.texto, fundo);
                assert!(r >= 4.5, "texto na faixa de {cor} no tema {nome}: {r:.2}");
            }
        }
    }

    #[test]
    fn pilulas_sao_legiveis_em_todos_os_temas() {
        // A pílula de estado põe a palavra em `texto` sobre o fundo tingido
        // da cor do estado: pelo menos 4,5:1 com destaque e ok também.
        for (nome, p, eh_claro) in TEMAS.map(|(nome, p)| (nome, p, matches!(nome, "claro" | "leitura"))) {
            for (cor, c) in [("destaque", p.destaque), ("ok", p.ok), ("suave", p.suave), ("alerta", p.alerta), ("erro", p.erro)] {
                let r = contraste(p.texto, fundo_tingido(p, c, eh_claro));
                assert!(r >= 4.5, "texto na pílula de {cor} no tema {nome}: {r:.2}");
            }
        }
    }

    #[test]
    fn linha_escolhida_e_calha_do_terminal_sao_legiveis() {
        // A linha escolhida da árvore leva `texto`; os números de linha da
        // pré-visualização vão em `suave` sobre o fundo do terminal.
        for (nome, p, eh_claro) in TEMAS.map(|(nome, p)| (nome, p, matches!(nome, "claro" | "leitura"))) {
            let escolhido = escolhido_em(p, eh_claro);
            let r = contraste(p.texto, escolhido);
            assert!(r >= 4.5, "texto na linha escolhida no tema {nome}: {r:.2}");
            // A escolhida se afasta do fundo pelo menos tanto quanto o realce
            // do mouse: com o mouse em outra linha, ela não some.
            let distancia = |c: Color32| {
                let (a, b) = (c, p.superficie_alta);
                (a.r() as f32 - b.r() as f32).abs() + (a.g() as f32 - b.g() as f32).abs() + (a.b() as f32 - b.b() as f32).abs()
            };
            assert!(distancia(escolhido) >= distancia(p.realce), "linha escolhida mais fraca que o realce no tema {nome}");
            let r = contraste(p.suave, p.terminal_fundo);
            assert!(r >= 4.5, "suave sobre o terminal no tema {nome}: {r:.2}");
        }
    }

    #[test]
    fn temas_claros_tem_os_mesmos_tamanhos_do_escuro() {
        let ctx = egui::Context::default();
        instalar(&ctx);
        let (escuro, claro) = (ctx.style_of(Theme::Dark), ctx.style_of(Theme::Light));
        assert_eq!(escuro.text_styles, claro.text_styles);
        assert_eq!(escuro.spacing.item_spacing, claro.spacing.item_spacing);
        assert_eq!(escuro.spacing.interact_size, claro.spacing.interact_size);
        // Sem piscar: um campo com foco não redesenha a tela parada.
        assert!(!escuro.visuals.text_cursor.blink && !claro.visuals.text_cursor.blink);
    }

    #[test]
    fn notas_sao_legiveis_em_todos_os_temas() {
        for tema in 0..3u8 {
            for (chave, _, _) in NOTA_BASE {
                let c = cor_nota_em(tema, chave);
                let tinta = contraste(c.tinta, c.fundo);
                let secundaria = contraste(c.secundaria, c.fundo);
                assert!(tinta >= 7.0, "tinta na nota {chave} no tema {tema}: {tinta:.2}");
                assert!(secundaria >= 4.5, "secundária na nota {chave} no tema {tema}: {secundaria:.2}");
            }
        }
    }

    #[test]
    fn bolinhas_de_cor_aparecem_nos_temas_claros() {
        for (tema, p) in [(1u8, &CLARO), (2, &LEITURA)] {
            for (chave, _, _) in NOTA_BASE {
                let borda = borda_da_bolinha(&cor_nota_em(tema, chave));
                for (nome, fundo) in [("superfície", p.superficie), ("superfície alta", p.superficie_alta)] {
                    let r = contraste(borda, fundo);
                    assert!(r >= 1.5, "bolinha {chave} no tema {tema} sobre a {nome}: {r:.2}");
                }
            }
        }
    }

    #[test]
    fn nota_se_separa_do_fundo() {
        for (tema, p) in [(1u8, &CLARO), (2, &LEITURA)] {
            for (chave, _, _) in NOTA_BASE {
                let r = contraste(cor_nota_em(tema, chave).linha, p.fundo);
                assert!(r >= 1.35, "borda da nota {chave} no tema {tema}: {r:.2}");
            }
        }
        for (chave, _, _) in NOTA_BASE {
            let r = contraste(cor_nota_em(0, chave).fundo, ESCURO.fundo);
            assert!(r >= 7.0, "nota {chave} no escuro: {r:.2}");
        }
    }

    #[test]
    fn codigo_e_legivel_e_aparece_no_escuro() {
        assert!(contraste(CODIGO.texto, CODIGO.fundo) >= 4.5);
        assert!(contraste(CODIGO.suave, CODIGO.fundo) >= 4.5);
        let luz = |c: Color32| 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
        assert!((luz(CODIGO.fundo) - luz(ESCURO.fundo)).abs() >= (luz(ESCURO.superficie) - luz(ESCURO.fundo)).abs());
    }

    #[test]
    fn selecao_aparece_no_fundo() {
        for (nome, p) in TEMAS {
            let r = contraste(p.destaque, p.fundo);
            assert!(r >= 3.0, "destaque sobre o fundo no tema {nome}: {r:.2}");
        }
    }

    #[test]
    fn texto_e_fundo_tem_contraste_em_todos_os_temas() {
        // Diferença de luminosidade simples entre texto e fundo, para nenhum tema ficar ilegível.
        let luz = |c: Color32| 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
        for (_, p) in TEMAS {
            assert!((luz(p.texto) - luz(p.fundo)).abs() > 150.0);
            assert!((luz(p.terminal_texto) - luz(p.terminal_fundo)).abs() > 150.0);
        }
    }
}
