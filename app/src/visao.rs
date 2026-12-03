//! A Visão geral do workspace (a home): quatro números, o que espera você,
//! o que está rodando, o quadro resumido, a daily e o que terminou hoje.
//! Só mostra e pede: o clique volta como `Acao` para a tela principal.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use crate::dados::{Coluna, Tarefa};
use crate::tema::{self, EstadoVisual, Icone, cores};

pub enum Acao {
    AbrirTarefa(i64),
    Quadro,
    Conversas,
    Daily,
    NovaTarefa,
    NovaConversa,
}

pub struct Vista<'a> {
    /// As tarefas do escopo (sem as conversas soltas).
    pub tarefas: Vec<&'a Tarefa>,
    /// O workspace (ou "todos os projetos"), depois da data no subtítulo.
    pub onde: &'a str,
    /// "2026-12-03".
    pub hoje: &'a str,
    /// Os agentes estão rodando de fato.
    pub rodando: bool,
    pub pode_criar: bool,
}

const GAP: f32 = 16.0;
const ALTURA_NUMERO: f32 = 92.0;
const LINHA: f32 = 52.0;
const CABECA: f32 = 44.0;

pub fn mostrar(ui: &mut Ui, v: &Vista) -> Vec<Acao> {
    let mut acoes = Vec::new();
    let p = cores();
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());

    // O cabeçalho: o título grande, a data e onde; as ações à direita.
    let cabeca = Rect::from_min_size(area.min, vec2(area.width(), 56.0));
    let pintor = ui.painter();
    pintor.text(cabeca.left_top() + vec2(4.0, 4.0), Align2::LEFT_TOP, "Visão geral", tema::forte(24.0), p.texto);
    pintor.text(
        cabeca.left_top() + vec2(4.0, 36.0),
        Align2::LEFT_TOP,
        format!("{} · {}", data_por_extenso(v.hoje), v.onde),
        FontId::proportional(13.0),
        p.suave,
    );
    let mut direita = ui.new_child(UiBuilder::new().max_rect(cabeca.shrink2(vec2(0.0, 8.0))).layout(egui::Layout::right_to_left(egui::Align::Min)));
    direita.spacing_mut().item_spacing = vec2(8.0, 0.0);
    if tema::botao_principal(&mut direita, "+ Nova tarefa", v.pode_criar).clicked() {
        acoes.push(Acao::NovaTarefa);
    }
    if tema::botao_secundario_com(&mut direita, "Nova conversa", v.pode_criar).clicked() {
        acoes.push(Acao::NovaConversa);
    }

    let esperam: Vec<&Tarefa> = v.tarefas.iter().copied().filter(|t| pede_voce(t)).collect();
    let rodando: Vec<&Tarefa> = if v.rodando { v.tarefas.iter().copied().filter(|t| trabalhando(t)).collect() } else { Vec::new() };
    let agentes = if v.rodando { v.tarefas.iter().flat_map(|t| &t.agentes).filter(|a| a.ativo && a.visual() == EstadoVisual::Trabalhando).count() } else { 0 };
    let hoje: Vec<&Tarefa> = v.tarefas.iter().copied().filter(|t| concluida_hoje(t, v.hoje)).collect();
    let andamento = v.tarefas.iter().filter(|t| matches!(t.coluna, Coluna::Trabalhando | Coluna::AguardandoVoce | Coluna::Revisao)).count();
    let backlog = v.tarefas.iter().filter(|t| t.coluna == Coluna::Backlog).count();
    let desde = esperam.iter().map(|t| t.motivo_desde.as_str()).filter(|h| !h.is_empty()).min();

    // Os quatro números, da mesma largura.
    let topo = cabeca.bottom() + 12.0;
    let largura = (area.width() - 3.0 * GAP) / 4.0;
    let numeros = [
        ("Esperam você", esperam.len(), frase_da_espera(esperam.len(), desde), p.alerta, Icone::Relogio),
        ("Agentes rodando", agentes, tarefas_texto(rodando.len(), "em"), p.ok, Icone::Agente),
        ("Em andamento", andamento, format!("{backlog} no backlog"), p.suave, Icone::Coluna),
        ("Concluídas hoje", hoje.len(), "no quadro de hoje".to_string(), p.concluido, Icone::Check),
    ];
    for (i, (rotulo, n, sub, cor, icone)) in numeros.into_iter().enumerate() {
        let rect = Rect::from_min_size(pos2(area.left() + i as f32 * (largura + GAP), topo), vec2(largura, ALTURA_NUMERO));
        numero(ui, rect, rotulo, n, &sub, cor, icone);
    }

    // Duas colunas que terminam juntas: o último cartão de cada uma estica até o pé.
    let corpo = Rect::from_min_max(pos2(area.left(), topo + ALTURA_NUMERO + GAP), area.max);
    let esquerda_l = ((corpo.width() - GAP) * 0.6).floor();
    let esq = Rect::from_min_max(corpo.min, pos2(corpo.left() + esquerda_l, corpo.bottom()));
    let dir = Rect::from_min_max(pos2(esq.right() + GAP, corpo.top()), corpo.max);

    // Esquerda: esperam você (até cinco linhas) e rodando agora.
    let linhas_espera = esperam.len().clamp(1, 5) as f32;
    let alto_espera = (CABECA + linhas_espera * LINHA + 12.0).min(esq.height() * 0.6);
    let r_espera = Rect::from_min_size(esq.min, vec2(esq.width(), alto_espera));
    let r_rodando = Rect::from_min_max(pos2(esq.left(), r_espera.bottom() + GAP), esq.max);

    let (mut c, link) = cartao(ui, r_espera, "Esperam você", Some(esperam.len()), Some("Todas as conversas"));
    if link.is_some_and(|l| l.clicked()) {
        acoes.push(Acao::Conversas);
    }
    if esperam.is_empty() {
        vazio(&mut c, "Nada esperando você.");
    }
    for t in esperam.iter().take(5) {
        let motivo = t.motivo.clone().unwrap_or_else(|| "espera sua resposta".into());
        let desde = if t.motivo_desde.is_empty() { String::new() } else { format!(" · desde {}", t.motivo_desde) };
        if linha(&mut c, t, p.alerta, false, &format!("{motivo} · {}{desde}", t.projeto), Some("Responder")) {
            acoes.push(Acao::AbrirTarefa(t.id));
        }
    }

    let (mut c, _) = cartao(ui, r_rodando, "Rodando agora", Some(rodando.len()), None);
    if rodando.is_empty() {
        vazio(&mut c, "Nenhum agente trabalhando agora.");
    }
    let cabe = ((r_rodando.height() - CABECA - 12.0) / LINHA).floor().max(0.0) as usize;
    for t in rodando.iter().take(cabe) {
        let quem =
            t.agentes.iter().find(|a| a.ativo && a.visual() == EstadoVisual::Trabalhando).map(|a| format!("{} · {}", a.nome_com_papel(), a.texto_estado()));
        let sub = format!("{} · {}", quem.unwrap_or_default(), t.projeto);
        if linha(&mut c, t, p.ok, true, &sub, Some("Abrir")) {
            acoes.push(Acao::AbrirTarefa(t.id));
        }
    }

    // Direita: o quadro resumido, a daily e o que terminou hoje.
    let r_quadro = Rect::from_min_size(dir.min, vec2(dir.width(), CABECA + 5.0 * 28.0 + 12.0));
    let r_daily = Rect::from_min_size(pos2(dir.left(), r_quadro.bottom() + GAP), vec2(dir.width(), CABECA + 64.0));
    let r_hoje = Rect::from_min_max(pos2(dir.left(), r_daily.bottom() + GAP), dir.max);

    let (mut c, link) = cartao(ui, r_quadro, "Quadro", None, Some("Abrir"));
    if link.is_some_and(|l| l.clicked()) {
        acoes.push(Acao::Quadro);
    }
    let contagem = |coluna: Coluna| {
        if coluna == Coluna::Concluido { hoje.len() } else { v.tarefas.iter().filter(|t| t.coluna == coluna).count() }
    };
    let maior = Coluna::TODAS.iter().map(|c| contagem(*c)).max().unwrap_or(0).max(1);
    for coluna in Coluna::TODAS {
        let n = contagem(coluna);
        let (r, _) = c.allocate_exact_size(vec2(c.available_width(), 28.0), Sense::hover());
        let cor = cor_da_coluna(coluna);
        let pintor = c.painter();
        pintor.circle_filled(pos2(r.left() + 4.0, r.center().y), 4.0, cor);
        let nome = if coluna == Coluna::Concluido { "Concluído hoje" } else { coluna.nome() };
        pintor.text(pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, nome, FontId::proportional(13.0), p.suave);
        pintor.text(pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, n.to_string(), tema::forte(13.0), p.texto);
        let barra = Rect::from_min_size(pos2(r.right() - 32.0 - 96.0, r.center().y - 2.0), vec2(96.0, 4.0));
        pintor.rect_filled(barra, CornerRadius::same(2), p.realce);
        if n > 0 {
            let cheia = Rect::from_min_size(barra.min, vec2((barra.width() * n as f32 / maior as f32).max(4.0), 4.0));
            pintor.rect_filled(cheia, CornerRadius::same(2), cor);
        }
    }

    let (mut c, link) = cartao(ui, r_daily, "Daily", None, Some("Abrir a daily"));
    if link.is_some_and(|l| l.clicked()) {
        acoes.push(Acao::Daily);
    }
    let pauta = v.tarefas.iter().filter(|t| t.coluna != Coluna::Backlog && (t.coluna != Coluna::Concluido || concluida_hoje(t, v.hoje))).count();
    c.label(
        egui::RichText::new(format!("{} para contar: o que andou, o que terminou e o que espera você.", tarefas_texto(pauta, ""))).size(13.0).color(p.suave),
    );

    let (mut c, _) = cartao(ui, r_hoje, "Concluídas hoje", Some(hoje.len()), None);
    if hoje.is_empty() {
        vazio(&mut c, "Nada concluído hoje ainda.");
    }
    let cabe = ((r_hoje.height() - CABECA - 12.0) / 30.0).floor().max(0.0) as usize;
    for t in hoje.iter().take(cabe) {
        let (r, resposta) = c.allocate_exact_size(vec2(c.available_width(), 30.0), Sense::click());
        let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
        if resposta.hovered() {
            c.painter().rect_filled(r.expand2(vec2(6.0, 0.0)), CornerRadius::same(tema::RAIO_CONTROLE), p.realce);
        }
        tema::desenhar_icone(c.painter(), pos2(r.left() + 7.0, r.center().y), Icone::Check, p.concluido);
        let texto = tema::cortar(
            c.painter(),
            &format!("{} · {}", t.titulo, t.projeto),
            egui::TextFormat::simple(FontId::proportional(13.0), p.texto),
            r.width() - 24.0,
            1,
            true,
        );
        c.painter().galley(pos2(r.left() + 22.0, r.center().y - texto.size().y / 2.0), texto, p.texto);
        if resposta.clicked() {
            acoes.push(Acao::AbrirTarefa(t.id));
        }
    }
    acoes
}

/// Um dos quatro números: o rótulo com o ícone, o valor grande e a frase.
fn numero(ui: &Ui, rect: Rect, rotulo: &str, n: usize, sub: &str, cor: Color32, icone: Icone) {
    let p = cores();
    fundo_do_cartao(ui, rect);
    let pintor = ui.painter();
    let x = rect.left() + 16.0;
    let selo = Rect::from_min_size(pos2(rect.right() - 16.0 - 28.0, rect.top() + 14.0), vec2(28.0, 28.0));
    pintor.rect_filled(selo, CornerRadius::same(tema::RAIO_CONTROLE), cor.gamma_multiply(0.14));
    tema::desenhar_icone(pintor, selo.center(), icone, cor);
    pintor.text(pos2(x, rect.top() + 16.0), Align2::LEFT_TOP, rotulo, FontId::proportional(12.5), p.suave);
    pintor.text(pos2(x, rect.top() + 34.0), Align2::LEFT_TOP, n.to_string(), tema::forte(26.0), if n > 0 { p.texto } else { p.suave });
    let sub = tema::cortar(pintor, sub, egui::TextFormat::simple(FontId::proportional(11.5), p.suave), rect.width() - 32.0, 1, true);
    pintor.galley(pos2(x, rect.bottom() - 14.0 - sub.size().y), sub, p.suave);
}

fn fundo_do_cartao(ui: &Ui, rect: Rect) {
    let p = cores();
    ui.painter().rect(rect, CornerRadius::same(tema::RAIO_CARTAO), p.superficie, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
}

/// Um cartão com o título (e a contagem) em cima e, à direita, um link.
/// Devolve o lugar do conteúdo e a resposta do link.
fn cartao(ui: &mut Ui, rect: Rect, titulo: &str, conta: Option<usize>, link: Option<&str>) -> (Ui, Option<egui::Response>) {
    let p = cores();
    fundo_do_cartao(ui, rect);
    let y = rect.top() + CABECA / 2.0 + 2.0;
    let pintor = ui.painter();
    let g = pintor.layout_no_wrap(titulo.to_owned(), tema::forte(15.0), p.texto);
    let largura = g.size().x;
    pintor.galley(pos2(rect.left() + 16.0, y - g.size().y / 2.0), g, p.texto);
    if let Some(n) = conta.filter(|n| *n > 0) {
        let texto = pintor.layout_no_wrap(n.to_string(), tema::forte(11.5), p.suave);
        let pilula = Rect::from_min_size(pos2(rect.left() + 16.0 + largura + 8.0, y - 10.0), vec2(texto.size().x + 14.0, 20.0));
        pintor.rect_filled(pilula, CornerRadius::same(10), p.realce);
        pintor.galley(pilula.center() - texto.size() / 2.0, texto, p.suave);
    }
    let resposta = link.map(|l| {
        let g = ui.painter().layout_no_wrap(format!("{l}  ›"), FontId::proportional(12.5), Color32::PLACEHOLDER);
        let r = Rect::from_min_size(pos2(rect.right() - 16.0 - g.size().x, y - g.size().y / 2.0), g.size());
        let resposta = ui.interact(r.expand(4.0), ui.id().with(("link", titulo)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let cor = if resposta.hovered() { p.texto } else { p.suave };
        ui.painter().galley(r.min, g, cor);
        resposta
    });
    let dentro = Rect::from_min_max(pos2(rect.left() + 16.0, rect.top() + CABECA), pos2(rect.right() - 16.0, rect.bottom() - 12.0));
    let mut filho = ui.new_child(UiBuilder::new().id_salt(("visao", titulo)).max_rect(dentro).layout(egui::Layout::top_down(egui::Align::Min)));
    filho.set_clip_rect(dentro.intersect(ui.clip_rect()));
    filho.spacing_mut().item_spacing = vec2(0.0, 0.0);
    (filho, resposta)
}

fn vazio(ui: &mut Ui, texto: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(texto).size(13.0).color(cores().suave));
}

/// Uma tarefa: o ponto, o título, a frase do estado e o botão à direita. Devolve o clique.
fn linha(ui: &mut Ui, t: &Tarefa, cor: Color32, cheio: bool, sub: &str, botao: Option<&str>) -> bool {
    let p = cores();
    let (r, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), LINHA), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resposta.hovered() {
        ui.painter().rect_filled(r.expand2(vec2(6.0, -2.0)), CornerRadius::same(tema::RAIO_CONTROLE), p.realce);
    }
    let centro = pos2(r.left() + 5.0, r.top() + 17.0);
    if cheio {
        ui.painter().circle_filled(centro, 4.0, cor);
    } else {
        ui.painter().circle_stroke(centro, 3.5, Stroke::new(1.5, cor));
    }
    let mut fim = r.right();
    let mut clicou = resposta.clicked();
    if let Some(b) = botao {
        let g = ui.painter().layout_no_wrap(b.to_owned(), FontId::proportional(13.0), Color32::PLACEHOLDER);
        let caixa = Rect::from_min_size(pos2(r.right() - g.size().x - 24.0, r.center().y - 15.0), vec2(g.size().x + 24.0, 30.0));
        let rb = ui.interact(caixa, resposta.id.with("botao"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let fundo = if rb.hovered() { p.realce } else { p.superficie_alta };
        ui.painter().rect(caixa, CornerRadius::same(tema::RAIO_CONTROLE), fundo, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
        ui.painter().galley(caixa.center() - g.size() / 2.0, g, p.texto);
        clicou |= rb.clicked();
        fim = caixa.left() - 12.0;
    }
    let largura = (fim - r.left() - 18.0).max(40.0);
    let titulo = tema::cortar(ui.painter(), &t.titulo, egui::TextFormat::simple(tema::forte(13.0), p.texto), largura, 1, true);
    ui.painter().galley(pos2(r.left() + 18.0, r.top() + 8.0), titulo, p.texto);
    let sub = tema::cortar(ui.painter(), sub, egui::TextFormat::simple(FontId::proportional(11.5), p.suave), largura, 1, true);
    ui.painter().galley(pos2(r.left() + 18.0, r.top() + 28.0), sub, p.suave);
    clicou
}

fn frase_da_espera(n: usize, desde: Option<&str>) -> String {
    match (n, desde) {
        (0, _) => "nada pendente".into(),
        (_, Some(h)) => format!("a mais antiga desde {h}"),
        (1, None) => "precisa da sua resposta".into(),
        _ => "precisam da sua resposta".into(),
    }
}

fn pede_voce(t: &Tarefa) -> bool {
    t.coluna == Coluna::AguardandoVoce || t.agentes.iter().any(|a| a.visual().espera_voce())
}

fn trabalhando(t: &Tarefa) -> bool {
    t.agentes.iter().any(|a| a.ativo && a.visual() == EstadoVisual::Trabalhando)
}

/// Como o quadro conta: o dia em que entrou no Concluído; num núcleo antigo,
/// o dia em que um agente terminou.
fn concluida_hoje(t: &Tarefa, hoje: &str) -> bool {
    if t.coluna != Coluna::Concluido {
        return false;
    }
    if !t.concluida_dia.is_empty() {
        return t.concluida_dia == hoje;
    }
    t.agentes.iter().any(|a| a.fim.as_ref().is_some_and(|f| f.data == hoje))
}

fn cor_da_coluna(c: Coluna) -> Color32 {
    let p = cores();
    match c {
        Coluna::Backlog => p.suave,
        Coluna::Trabalhando => p.ok,
        Coluna::AguardandoVoce => p.alerta,
        Coluna::Revisao => p.destaque,
        Coluna::Concluido => p.concluido,
    }
}

/// "1 tarefa", "3 tarefas" (com a preposição antes, se houver).
fn tarefas_texto(n: usize, antes: &str) -> String {
    let base = if n == 1 { "1 tarefa".to_string() } else { format!("{n} tarefas") };
    if antes.is_empty() { base } else { format!("{antes} {base}") }
}

/// "2026-12-03" → "quinta, 3 de dezembro".
pub fn data_por_extenso(iso: &str) -> String {
    let partes: Vec<i64> = iso.split('-').filter_map(|x| x.parse().ok()).collect();
    let [ano, mes, dia] = partes[..] else { return iso.to_string() };
    const MESES: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
    const DIAS: [&str; 7] = ["domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado"];
    // Sakamoto: o dia da semana de uma data do calendário gregoriano.
    const T: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    if !(1..=12).contains(&mes) {
        return iso.to_string();
    }
    let a = if mes < 3 { ano - 1 } else { ano };
    let semana = (a + a / 4 - a / 100 + a / 400 + T[(mes - 1) as usize] + dia).rem_euclid(7) as usize;
    format!("{}, {} de {}", DIAS[semana], dia, MESES[(mes - 1) as usize])
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn data_por_extenso_acerta_o_dia_da_semana() {
        assert_eq!(data_por_extenso("2026-12-03"), "quinta, 3 de dezembro");
        assert_eq!(data_por_extenso("2026-01-01"), "quinta, 1 de janeiro");
        assert_eq!(data_por_extenso("2024-02-29"), "quinta, 29 de fevereiro");
        assert_eq!(data_por_extenso("x"), "x");
    }
}
