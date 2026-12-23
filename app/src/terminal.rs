//! Um terminal de agente: a conexão com o núcleo roda numa thread própria,
//! o alacritty_terminal interpreta a saída e o egui desenha a grade.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};
use eframe::egui::{self, Color32, FontId, Sense, text::LayoutJob, text::TextFormat};
use tungstenite::Message;

use crate::copiar::{self, Destaques};
use crate::tema::{self, cores};
use crate::terminal_clique;
use crate::terminal_selecao::Edicao;

/// O que separa as palavras no clique duplo.
const SEPARADORES: &str = ",│`|\"' ()[]{}<>\t";
const CONFIRMAR_A_CADA: usize = 64 * 1024;
/// Por enquanto o terminal não precisa avisar nada à tela.
pub struct Ouvinte;
impl EventListener for Ouvinte {}

enum ParaNucleo {
    Digitacao(Vec<u8>),
    Texto(String),
}

pub struct TerminalAgente {
    term: Arc<Mutex<Term<Ouvinte>>>,
    envio: Sender<ParaNucleo>,
    /// Acorda a thread de rede, que dorme no poll, quando há algo para enviar.
    despertador: Despertador,
    tamanho: (usize, usize),
    intervalo: Cell<u32>,
    /// O programa do terminal terminou (ou a conexão caiu).
    encerrado: Arc<AtomicBool>,
    /// Quando houve a última colagem de texto, para não tratar o mesmo Ctrl+V como imagem.
    colou_texto_em: Cell<f64>,
    area: Cell<Option<egui::Rect>>,
    /// Rolagem da rodinha que ainda não completou uma linha (a rolagem suave chega aos pedaços).
    rolagem_pendente: Cell<f32>,
    /// Pedir o teclado no próximo quadro (uma vez só): a gaveta de arquivos devolve o foco.
    focar: Cell<bool>,
    /// Já passou pelo primeiro foco, que acerta o tamanho e pede ao programa
    /// que redesenhe (veja `mostrar`).
    redesenhou: bool,
    /// Para reconectar no tamanho certo: o caminho sem o tamanho, a tela e o
    /// contador de bytes.
    base: String,
    ctx: egui::Context,
    bytes: Arc<AtomicU64>,
    /// Terminal com tamanho próprio (o do Play): não decide o tamanho dos
    /// terminais dos agentes nem nasce no deles.
    independente: bool,
    /// Os trechos da conversa que se copiam com um clique.
    destaques: Destaques,
    /// A seleção na caixa de texto do Claude Code, que se edita.
    edicao: RefCell<Edicao>,
}

/// Tamanho do terminal em foco (colunas << 16 | linhas), ou 0 enquanto nenhum
/// foi medido. Só o terminal em foco decide o tamanho do terminal no núcleo:
/// um programa como o Claude Code redesenha a cada mudança de tamanho, e um
/// desenho feito em outra largura fica embaralhado.
static TAMANHO_EM_FOCO: AtomicU32 = AtomicU32::new(0);

/// O tamanho em que um terminal novo deve nascer, se a tela já sabe.
pub fn tamanho_em_foco() -> Option<(u16, u16)> {
    match TAMANHO_EM_FOCO.load(Ordering::Relaxed) {
        0 => None,
        v => Some(((v >> 16) as u16, v as u16)),
    }
}

fn guardar_tamanho_em_foco(colunas: usize, linhas: usize) {
    TAMANHO_EM_FOCO.store(((colunas.min(u16::MAX as usize) as u32) << 16) | linhas.min(u16::MAX as usize) as u32, Ordering::Relaxed);
}

const MARGEM: f32 = 4.0;

/// Quantas colunas e linhas cabem em `rect` com a fonte do terminal.
fn grade(ui: &egui::Ui, rect: egui::Rect, tamanho_fonte: f32) -> (usize, usize, egui::Vec2) {
    let letra = ui.painter().layout_no_wrap("M".into(), FontId::monospace(tamanho_fonte), cores().terminal_texto).size();
    let colunas = (((rect.width() - 2.0 * MARGEM) / letra.x) as usize).max(10);
    let linhas = (((rect.height() - 2.0 * MARGEM) / letra.y) as usize).max(3);
    (colunas, linhas, letra)
}

/// Calcula o tamanho do terminal em foco antes de ele existir (a tarefa ainda
/// não tem agente), para o primeiro agente já nascer do tamanho certo.
pub fn estimar_em_foco(ui: &egui::Ui, rect: egui::Rect, tamanho_fonte: f32) {
    let (colunas, linhas, _) = grade(ui, rect, tamanho_fonte);
    guardar_tamanho_em_foco(colunas, linhas);
}

/// Ritmos de atualização pedidos ao núcleo, em milissegundos.
pub const TEMPO_REAL: u32 = 16;
pub const MINIATURA: u32 = 250;
pub const SO_CARTAO: u32 = 1000;

impl TerminalAgente {
    /// Liga a tela ao terminal do núcleo em `caminho` (o WebSocket de um agente
    /// ou, na demonstração, de um terminal de teste).
    pub fn conectar(caminho: String, ctx: egui::Context, bytes: Arc<AtomicU64>, intervalo: u32) -> Self {
        Self::conectar_com(caminho, ctx, bytes, intervalo, tamanho_em_foco(), false)
    }

    /// Um terminal com tamanho próprio, fora da regra do terminal em foco.
    pub fn conectar_independente(caminho: String, ctx: egui::Context, bytes: Arc<AtomicU64>) -> Self {
        Self::conectar_com(caminho, ctx, bytes, TEMPO_REAL, None, true)
    }

    fn conectar_com(caminho: String, ctx: egui::Context, bytes: Arc<AtomicU64>, intervalo: u32, inicial: Option<(u16, u16)>, independente: bool) -> Self {
        // Nasce no tamanho do terminal em foco, que a conexão também informa ao
        // núcleo: o histórico chega desenhado na largura certa.
        let tamanho = inicial.map_or((80, 24), |(c, l)| (c as usize, l as usize));
        let base = caminho;
        let caminho = match inicial {
            Some((c, l)) => format!("{base}?cols={c}&rows={l}"),
            None => format!("{base}?"),
        };
        // Dois cliques pegam a palavra; sem o ":" entre os separadores, um
        // link ou um "arquivo.rs:120" vem inteiro.
        let config = Config { scrolling_history: 1000, semantic_escape_chars: SEPARADORES.to_owned(), ..Config::default() };
        let term = Arc::new(Mutex::new(Term::new(config, &TermSize::new(tamanho.0, tamanho.1), Ouvinte)));
        let (envio, recebimento) = mpsc::channel();
        let term_rede = term.clone();
        let encerrado = Arc::new(AtomicBool::new(false));
        let encerrado_rede = encerrado.clone();
        let (despertador, alarme) = Despertador::novo();
        let (ctx_rede, bytes_rede) = (ctx.clone(), bytes.clone());
        thread::spawn(move || {
            conexao(&caminho, intervalo, term_rede, recebimento, alarme, &ctx_rede, bytes_rede);
            encerrado_rede.store(true, Ordering::Relaxed);
            ctx_rede.request_repaint();
        });
        Self {
            term,
            envio,
            despertador,
            tamanho,
            intervalo: Cell::new(intervalo),
            encerrado,
            colou_texto_em: Cell::new(0.0),
            area: Cell::new(None),
            rolagem_pendente: Cell::new(0.0),
            focar: Cell::new(false),
            redesenhou: false,
            base,
            ctx,
            bytes,
            independente,
            destaques: Destaques::default(),
            edicao: RefCell::default(),
        }
    }

    /// Um terminal sem núcleo com a saída já escrita, para as fotos.
    #[cfg(test)]
    pub fn de_teste(ctx: &egui::Context, saida: &str) -> Self {
        let mut t = Self::conectar_com("teste".into(), ctx.clone(), Arc::default(), TEMPO_REAL, Some((90, 60)), true);
        t.redesenhou = true;
        let mut leitor: Processor = Processor::new();
        leitor.advance(&mut *t.term.lock().unwrap(), saida.replace('\n', "\r\n").as_bytes());
        t
    }

    fn mandar(&self, msg: ParaNucleo) {
        if self.envio.send(msg).is_ok() {
            self.despertador.acordar();
        }
    }

    /// Colunas e linhas do terminal agora.
    pub fn tamanho(&self) -> (u16, u16) {
        (self.tamanho.0.min(u16::MAX as usize) as u16, self.tamanho.1.min(u16::MAX as usize) as u16)
    }

    /// Os trechos da conversa do agente que ganham o botão de copiar.
    pub fn destacar(&mut self, trechos: Arc<Vec<copiar::Trecho>>) {
        self.destaques.trocar(trechos);
    }

    /// O retângulo onde o terminal foi desenhado no último quadro (para a captura).
    pub fn area(&self) -> Option<egui::Rect> {
        self.area.get()
    }

    /// O terminal pede o teclado no próximo quadro.
    pub fn focar(&self) {
        self.focar.set(true);
    }

    pub fn encerrado(&self) -> bool {
        self.encerrado.load(Ordering::Relaxed)
    }

    /// Envia uma mensagem para o agente, como se tivesse sido digitada e seguida de Enter.
    pub fn enviar(&self, texto: &str) {
        let mut bytes = colagem(texto);
        bytes.push(b'\r');
        self.term.lock().unwrap().scroll_display(Scroll::Bottom);
        self.mandar(ParaNucleo::Digitacao(bytes));
    }

    /// Muda o ritmo em que o núcleo envia a saída deste terminal.
    pub fn definir_intervalo(&self, ms: u32) {
        if self.intervalo.replace(ms) != ms {
            self.mandar(ParaNucleo::Texto(format!(r#"{{"intervalo":{ms}}}"#)));
        }
    }

    /// A linha onde o agente está escrevendo, para mostrar no cartão.
    pub fn ultima_linha(&self) -> String {
        let term = self.term.lock().unwrap();
        let grid = term.grid();
        let cursor = grid.cursor.point.line.0;
        for linha in [cursor, cursor - 1] {
            if linha < grid.topmost_line().0 {
                break;
            }
            let texto: String = (0..grid.columns()).map(|c| grid[Line(linha)][Column(c)].c).collect();
            let texto = texto.trim();
            if !texto.is_empty() {
                return texto.to_string();
            }
        }
        String::new()
    }

    /// Desenha o terminal. Só o terminal `em_foco` muda o tamanho do terminal
    /// no núcleo; uma miniatura mostra a mesma grade com letra menor, cortada.
    pub fn mostrar(&mut self, ui: &mut egui::Ui, tamanho_fonte: f32, em_foco: bool) -> egui::Response {
        // Id fixo pelo terminal: o automático muda quando algo antes dele na
        // tela muda de um quadro para o outro, e o foco do teclado se perdia.
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let resposta = ui.interact(rect, egui::Id::new(("terminal", self.base.as_str(), em_foco)), Sense::click_and_drag());
        self.area.set(Some(rect));
        let pintor = ui.painter_at(rect);
        pintor.rect_filled(rect, 0.0, cores().terminal_fundo);

        let fonte = FontId::monospace(tamanho_fonte);
        let margem = MARGEM;
        let (colunas, linhas, letra) = grade(ui, rect, tamanho_fonte);

        if em_foco && !self.redesenhou && (colunas, linhas) != self.tamanho {
            // Conectou antes de a tela saber o tamanho (a Colmeia acabou de
            // abrir): o histórico foi desenhado em outra largura e embaralhou.
            // Reconecta já no tamanho certo para ele chegar de novo.
            if !self.independente {
                guardar_tamanho_em_foco(colunas, linhas);
            }
            let focar = self.focar.get();
            let tamanho = Some((colunas.min(u16::MAX as usize) as u16, linhas.min(u16::MAX as usize) as u16));
            *self = Self::conectar_com(self.base.clone(), self.ctx.clone(), self.bytes.clone(), self.intervalo.get(), tamanho, self.independente);
            self.focar.set(focar);
        }
        let mut term = self.term.lock().unwrap();
        if em_foco {
            if !self.independente {
                guardar_tamanho_em_foco(colunas, linhas);
            }
            if (colunas, linhas) != self.tamanho {
                self.tamanho = (colunas, linhas);
                term.resize(TermSize::new(colunas, linhas));
                self.mandar(ParaNucleo::Texto(format!(r#"{{"cols":{colunas},"rows":{linhas}}}"#)));
            }
            if self.focar.get() && self.redesenhou {
                // Ao ganhar o foco, o tamanho vai de novo: se alguém mudou o
                // terminal do núcleo por fora, ele volta ao da tela.
                self.mandar(ParaNucleo::Texto(format!(r#"{{"cols":{colunas},"rows":{linhas}}}"#)));
            }
            if !self.redesenhou {
                // Uma linha a menos e de volta: o programa recebe a mudança de
                // tamanho e redesenha, como no Ctrl+L.
                self.redesenhou = true;
                if linhas > 1 {
                    self.mandar(ParaNucleo::Texto(format!(r#"{{"cols":{colunas},"rows":{}}}"#, linhas - 1)));
                    self.mandar(ParaNucleo::Texto(format!(r#"{{"cols":{colunas},"rows":{linhas}}}"#)));
                }
            }
        }
        let linhas = self.tamanho.1;

        if resposta.hovered() {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            if delta != 0.0 {
                let total = self.rolagem_pendente.get() + delta / letra.y;
                let passos = total.trunc() as i32;
                self.rolagem_pendente.set(total - passos as f32);
                if passos != 0 {
                    let modo = *term.mode();
                    if modo.intersects(TermMode::MOUSE_MODE) {
                        // O programa pediu o mouse (o Claude Code em tela cheia guarda a
                        // conversa e rola sozinho): a rodinha vai para ele, na célula do ponteiro.
                        let ponteiro = ui.input(|i| i.pointer.hover_pos()).unwrap_or(rect.min);
                        let coluna = ((ponteiro.x - rect.min.x - margem) / letra.x).max(0.0) as usize;
                        let linha = ((ponteiro.y - rect.min.y - margem) / letra.y).max(0.0) as usize;
                        let celula = (coluna.min(self.tamanho.0 - 1) + 1, linha.min(self.tamanho.1 - 1) + 1);
                        let seq = rodinha(passos, celula, modo.contains(TermMode::SGR_MOUSE));
                        self.mandar(ParaNucleo::Digitacao(seq));
                    } else if modo.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
                        // Tela cheia sem mouse (less, man): a rodinha vira setas, como nos terminais comuns.
                        let seta: &[u8] = match (passos > 0, modo.contains(TermMode::APP_CURSOR)) {
                            (true, false) => b"\x1b[A",
                            (true, true) => b"\x1bOA",
                            (false, false) => b"\x1b[B",
                            (false, true) => b"\x1bOB",
                        };
                        self.mandar(ParaNucleo::Digitacao(seta.repeat(passos.unsigned_abs().min(10) as usize)));
                    } else {
                        term.scroll_display(Scroll::Delta(passos));
                    }
                }
            }
        }
        // Seleção com o mouse, como nos terminais comuns: arrastar seleciona,
        // dois cliques pegam a palavra e três a linha. Isso nunca vai para o
        // programa, então funciona mesmo quando ele pediu o mouse; só o clique
        // simples no texto que está sendo digitado vai, e leva o cursor até ali.
        let deslocamento = term.grid().display_offset();
        let celula = |pos| celula_em(pos, rect, letra, self.tamanho, deslocamento);
        let mut edicao = self.edicao.borrow_mut();
        edicao.manter(&mut term, ui.input(|i| i.time));
        if resposta.drag_started() {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                let (ponto, lado) = celula(pos);
                edicao.comecar_arrasto(&term, ponto);
                term.selection = Some(Selection::new(SelectionType::Simple, ponto, lado));
            }
        } else if resposta.triple_clicked() || resposta.double_clicked() {
            let tipo = if resposta.triple_clicked() { SelectionType::Lines } else { SelectionType::Semantic };
            if let Some(pos) = resposta.interact_pointer_pos() {
                let (ponto, lado) = celula(pos);
                term.selection = Some(Selection::new(tipo, ponto, lado));
                edicao.marcar(&term);
            }
        } else if resposta.clicked_by(egui::PointerButton::Primary) {
            // Não `clicked()`: o egui também conta como clique o Espaço e o Enter
            // no que tem o foco, e digitar um espaço largaria a seleção.
            edicao.largar(&mut term);
            if em_foco
                && !edicao.ocupada()
                && ui.input(|i| i.modifiers.is_none())
                && let Some(pos) = resposta.interact_pointer_pos()
                && let Some(seq) = terminal_clique::mover_cursor(&term, celula(pos).0)
            {
                self.mandar(ParaNucleo::Digitacao(seq));
            }
        }
        if resposta.dragged()
            && let Some(pos) = resposta.interact_pointer_pos()
        {
            let (ponto, lado) = celula(pos);
            let (ponto, lado) = edicao.prender(&term, ponto, lado);
            if let Some(selecao) = term.selection.as_mut() {
                selecao.update(ponto, lado);
                edicao.marcar(&term);
            }
        }
        if edicao.ocupada() {
            if let Some(seq) = edicao.avancar(&term, ui.input(|i| i.time)) {
                self.mandar(ParaNucleo::Digitacao(seq));
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        }
        if resposta.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }

        // O terminal só recebe o teclado depois de clicado, como qualquer campo de
        // texto; assim a caixa de mensagem do painel e o terminal convivem.
        if resposta.clicked() || resposta.drag_started() || self.focar.take() {
            ui.memory_mut(|m| m.request_focus(resposta.id));
        }
        let com_teclado = ui.memory(|m| m.has_focus(resposta.id));
        if com_teclado {
            // Tab, setas e Esc vão para o terminal em vez de mover o foco da tela.
            let filtro = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ui.memory_mut(|m| m.set_focus_lock_filter(resposta.id, filtro));
            self.ler_teclado(ui, &mut term, &mut edicao);
        }

        // Os trechos que se copiam: o bloco vai por baixo do texto.
        if em_foco && !self.destaques.vazio() {
            let grade = copiar::Grade { origem: rect.min + egui::vec2(margem, margem), letra, direita: rect.right() - margem };
            let mut filho = ui.new_child(egui::UiBuilder::new().id_salt("copiar").max_rect(rect));
            filho.set_clip_rect(rect.intersect(ui.clip_rect()));
            if self.destaques.mostrar(&mut filho, resposta.id, linhas_da_tela(&term), &grade) {
                // Copiar não tira o teclado do terminal.
                ui.memory_mut(|m| m.request_focus(resposta.id));
            }
        }

        // Uma linha de texto por linha da tela, juntando trechos da mesma cor.
        // O recuo da caixa do Claude Code não faz parte do texto selecionado nela.
        let recuo = if edicao.editavel(&term) { terminal_clique::RECUO } else { 0 };
        let conteudo = term.renderable_content();
        let deslocamento = conteudo.display_offset as i32;
        let mut trabalho = LayoutJob::default();
        let mut trecho = String::new();
        let mut cor_trecho = cores().terminal_texto;
        // A última cor convertida: as células vizinhas quase sempre repetem.
        let mut ultima_cor: (Option<(Color, Flags)>, Color32) = (None, cores().terminal_texto);
        let mut linha_atual = 0;
        // A letra da linha, como em `linhas_da_tela`: é por ela que o código tem cor.
        let mut letra_atual = 0;
        let selecao = conteudo.selection;
        let fundo_selecao = cores().destaque.gamma_multiply(0.35);
        let desenhar = |trabalho: &mut LayoutJob, linha: i32| {
            let galeria = pintor.layout_job(std::mem::take(trabalho));
            let pos = rect.min + egui::vec2(margem, margem + linha as f32 * letra.y);
            pintor.galley(pos, galeria, cores().terminal_texto);
        };
        for celula in conteudo.display_iter {
            let linha = celula.point.line.0 + deslocamento;
            if linha != linha_atual {
                fechar_trecho(&mut trabalho, &mut trecho, cor_trecho, &fonte);
                desenhar(&mut trabalho, linha_atual);
                linha_atual = linha;
                letra_atual = 0;
            }
            if celula.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            if celula.point.column.0 >= recuo && selecao.is_some_and(|s| s.contains(celula.point)) {
                let largura = if celula.flags.contains(Flags::WIDE_CHAR) { 2.0 } else { 1.0 };
                let pos = rect.min + egui::vec2(margem + celula.point.column.0 as f32 * letra.x, margem + linha as f32 * letra.y);
                pintor.rect_filled(egui::Rect::from_min_size(pos, egui::vec2(letra.x * largura, letra.y)), 0.0, fundo_selecao);
            }
            let chave = (celula.fg, celula.flags & Flags::DIM);
            let cor = if ultima_cor.0 == Some(chave) {
                ultima_cor.1
            } else {
                let c = converter_cor(celula.fg, celula.flags);
                ultima_cor = (Some(chave), c);
                c
            };
            let do_codigo = if em_foco { self.destaques.cor(linha.max(0) as usize, letra_atual) } else { None };
            letra_atual += 1;
            let cor = do_codigo.unwrap_or(cor);
            if cor != cor_trecho {
                fechar_trecho(&mut trabalho, &mut trecho, cor_trecho, &fonte);
                cor_trecho = cor;
            }
            trecho.push(celula.c);
        }
        fechar_trecho(&mut trabalho, &mut trecho, cor_trecho, &fonte);
        desenhar(&mut trabalho, linha_atual);

        let cursor = conteudo.cursor.point;
        let linha_cursor = cursor.line.0 + deslocamento;
        if (0..linhas as i32).contains(&linha_cursor) {
            let pos = rect.min + egui::vec2(margem + cursor.column.0 as f32 * letra.x, margem + linha_cursor as f32 * letra.y);
            let caixa = egui::Rect::from_min_size(pos, letra);
            let cor = cores().destaque;
            if com_teclado {
                pintor.rect_filled(caixa, 0.0, cor.gamma_multiply(0.6));
            } else {
                pintor.rect_stroke(caixa, 0.0, (1.0, cor), egui::StrokeKind::Inside);
            }
        }
        resposta.context_menu(|ui| {
            let texto = texto_selecionado(&term, &edicao);
            if ui.add_enabled(texto.is_some(), egui::Button::new("Copiar")).clicked() {
                ui.ctx().copy_text(texto.unwrap_or_default());
                ui.close();
            }
            if self.destaques.tem_resposta() && ui.button("Copiar a última resposta").clicked() {
                self.destaques.copiar_resposta(ui.ctx());
                ui.memory_mut(|m| m.request_focus(resposta.id));
                ui.close();
            }
            // Só na caixa de texto do Claude Code.
            if edicao.recortavel(&term) && ui.button("Recortar").clicked() {
                ui.ctx().copy_text(edicao.copiar(&term).unwrap_or_default());
                if let Some(seq) = edicao.apagar(&mut term, ui.input(|i| i.time)) {
                    self.mandar(ParaNucleo::Digitacao(seq));
                }
                ui.close();
            }
            if edicao.pode_selecionar_tudo(&term) && ui.add(egui::Button::new("Selecionar tudo").shortcut_text("Ctrl+Shift+A")).clicked() {
                edicao.selecionar_tudo(&mut term);
                ui.memory_mut(|m| m.request_focus(resposta.id));
                ui.close();
            }
        });
        resposta
    }

    /// Lê o teclado da tela. Recebe o terminal já travado por quem chama, porque
    /// o Mutex não pode ser travado duas vezes pela mesma thread.
    fn ler_teclado(&self, ui: &egui::Ui, term: &mut Term<Ouvinte>, edicao: &mut Edicao) {
        let cursor_de_aplicacao = term.mode().contains(TermMode::APP_CURSOR);
        let mut saida = Vec::new();
        let mut rolar: Option<Scroll> = None;
        let mut copiar = None;
        // As teclas que selecionam andam com o cursor e deixam a seleção.
        let mut selecionou = false;
        // O que edita a seleção sai já, depois do que foi digitado antes: o que
        // vier em seguida pode ter de esperar por ele.
        let ja = |saida: &mut Vec<u8>, seq: Vec<u8>| self.mandar(ParaNucleo::Digitacao([std::mem::take(saida), seq].concat()));
        ui.input(|i| {
            // Alt + tecla chega como texto; no terminal vira ESC antes da letra.
            let alt = i.modifiers.alt && !i.modifiers.ctrl;
            for evento in &i.events {
                match evento {
                    egui::Event::Text(t) => {
                        if alt {
                            saida.push(0x1b);
                        } else if let Some(seq) = edicao.apagar(term, i.time) {
                            // Digitar por cima da seleção na caixa troca o texto.
                            ja(&mut saida, seq);
                        }
                        saida.extend_from_slice(t.as_bytes());
                    }
                    egui::Event::Paste(t) => {
                        self.colou_texto_em.set(i.time);
                        if let Some(seq) = edicao.apagar(term, i.time) {
                            ja(&mut saida, seq);
                        }
                        saida.extend_from_slice(&colagem(t));
                    }
                    // O egui transforma Ctrl+C e Ctrl+X em copiar e recortar. Com algo
                    // selecionado, Ctrl+C (ou Ctrl+Shift+C) copia; sem seleção, eles são
                    // os de sempre no terminal (interromper, e o Ctrl+X dos editores).
                    egui::Event::Copy => match texto_selecionado(term, edicao) {
                        Some(texto) => copiar = Some(texto),
                        None if !i.modifiers.shift => saida.push(0x03),
                        None => {}
                    },
                    egui::Event::Cut if edicao.recortavel(term) => {
                        copiar = edicao.copiar(term);
                        ja(&mut saida, edicao.apagar(term, i.time).unwrap_or_default());
                    }
                    // Com linhas fora da tela, recortar perderia parte do texto.
                    egui::Event::Cut if edicao.editavel(term) => {}
                    egui::Event::Cut => saida.push(0x18),
                    // Ctrl+V sem texto na área de transferência (uma imagem, por exemplo):
                    // o egui não avisa a colagem, só a tecla solta. O Ctrl+V vai para o
                    // programa, e o Claude Code lê a imagem da área de transferência.
                    egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. } if modifiers.command && i.time - self.colou_texto_em.get() > 0.5 => {
                        saida.push(0x16)
                    }
                    egui::Event::Key { key, pressed: true, modifiers, .. } => {
                        // Shift + PgUp/PgDn rolam o histórico da tela, como nos terminais comuns.
                        match key {
                            egui::Key::PageUp if modifiers.shift && !modifiers.ctrl => rolar = Some(Scroll::PageUp),
                            egui::Key::PageDown if modifiers.shift && !modifiers.ctrl => rolar = Some(Scroll::PageDown),
                            egui::Key::A if modifiers.ctrl && modifiers.shift => selecionou |= edicao.selecionar_tudo(term),
                            // Ctrl+Z não vai para o programa (veja `sequencia`); na caixa do
                            // Claude Code ele desfaz, pelo Ctrl+_ que é o desfazer dele.
                            egui::Key::Z if modifiers.ctrl && !modifiers.shift && !modifiers.alt && Edicao::na_caixa(term) => saida.push(0x1f),
                            egui::Key::Backspace | egui::Key::Delete if edicao.editavel(term) => {
                                if let Some(seq) = edicao.apagar(term, i.time) {
                                    ja(&mut saida, seq);
                                }
                            }
                            _ => {
                                if let Some(seq) = edicao.tecla(term, *key, *modifiers) {
                                    selecionou = true;
                                    ja(&mut saida, seq);
                                } else if let Some(seq) = sequencia(*key, *modifiers, cursor_de_aplicacao) {
                                    saida.extend_from_slice(&seq);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
        if let Some(r) = rolar {
            term.scroll_display(r);
        }
        if let Some(texto) = copiar {
            ui.ctx().copy_text(texto);
            edicao.largar(term);
        }
        if selecionou {
            term.scroll_display(Scroll::Bottom);
        }
        if !saida.is_empty() {
            edicao.largar(term);
            term.scroll_display(Scroll::Bottom);
            if let Some(saida) = edicao.enfileirar(saida) {
                self.mandar(ParaNucleo::Digitacao(saida));
            }
        }
    }
}

/// O texto selecionado: na caixa do Claude Code, sem o recuo dela.
fn texto_selecionado(term: &Term<Ouvinte>, edicao: &Edicao) -> Option<String> {
    edicao.copiar(term).or_else(|| term.selection_to_string()).filter(|t| !t.is_empty())
}

/// O texto de cada linha que está na tela, contando a rolagem.
fn linhas_da_tela(term: &Term<Ouvinte>) -> Vec<String> {
    let grade = term.grid();
    let deslocamento = grade.display_offset() as i32;
    let da_linha = |l: i32| {
        let linha = &grade[Line(l - deslocamento)];
        let celulas = (0..grade.columns()).map(|c| &linha[Column(c)]);
        celulas.filter(|c| !c.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)).map(|c| c.c).collect()
    };
    (0..grade.screen_lines() as i32).map(da_linha).collect()
}

/// O que uma tecla especial manda para o programa do terminal, como num xterm.
/// Letras e símbolos comuns chegam como texto e não passam por aqui.
fn sequencia(tecla: egui::Key, m: egui::Modifiers, cursor_de_aplicacao: bool) -> Option<Vec<u8>> {
    use egui::Key::*;
    let esc = |resto: &[u8]| [b"\x1b".as_slice(), resto].concat();
    // Parâmetro de modificadores do xterm: 1 + Shift + 2·Alt + 4·Ctrl.
    let parametro = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let com_alt = |b: Vec<u8>| if m.alt { esc(&b) } else { b };

    if m.ctrl {
        // Ctrl+Z suspenderia o programa (o Claude Code se manda um SIGTSTP),
        // e aqui não há shell para trazê-lo de volta: não vai.
        if tecla == Z && !m.alt {
            return Some(Vec::new());
        }
        let nome = tecla.name();
        if nome.len() == 1 && nome.as_bytes()[0].is_ascii_uppercase() {
            // Ctrl+letra é o caractere de controle da letra (Ctrl+A = 1 ... Ctrl+Y = 25).
            return Some(com_alt(vec![nome.as_bytes()[0] - b'A' + 1]));
        }
        let controle = match tecla {
            Space => Some(0x00),
            OpenBracket => Some(0x1b),
            Backslash => Some(0x1c),
            CloseBracket => Some(0x1d),
            Slash | Minus => Some(0x1f),
            // Ctrl+Backspace apaga a palavra anterior, como Ctrl+W.
            Backspace => Some(0x17),
            _ => None,
        };
        if let Some(c) = controle {
            return Some(com_alt(vec![c]));
        }
    }

    let seta = |letra: u8| {
        if parametro > 1 {
            format!("\x1b[1;{parametro}{}", letra as char).into_bytes()
        } else if cursor_de_aplicacao {
            vec![0x1b, b'O', letra]
        } else {
            vec![0x1b, b'[', letra]
        }
    };
    let til = |n: u8| {
        if parametro > 1 { format!("\x1b[{n};{parametro}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() }
    };
    let funcao = |letra: u8| {
        if parametro > 1 { format!("\x1b[1;{parametro}{}", letra as char).into_bytes() } else { vec![0x1b, b'O', letra] }
    };

    let seq = match tecla {
        // Shift, Ctrl e Alt+Enter quebram a linha no Claude Code sem enviar.
        Enter if m.shift || m.alt || m.ctrl => esc(b"\r"),
        Enter => b"\r".to_vec(),
        Tab if m.shift => b"\x1b[Z".to_vec(),
        Tab => b"\t".to_vec(),
        Backspace => com_alt(vec![0x7f]),
        Escape => vec![0x1b],
        ArrowUp => seta(b'A'),
        ArrowDown => seta(b'B'),
        ArrowRight => seta(b'C'),
        ArrowLeft => seta(b'D'),
        Home => seta(b'H'),
        End => seta(b'F'),
        Insert => til(2),
        Delete => til(3),
        PageUp => til(5),
        PageDown => til(6),
        F1 => funcao(b'P'),
        F2 => funcao(b'Q'),
        F3 => funcao(b'R'),
        F4 => funcao(b'S'),
        F5 => til(15),
        F6 => til(17),
        F7 => til(18),
        F8 => til(19),
        F9 => til(20),
        F10 => til(21),
        F11 => til(23),
        F12 => til(24),
        _ => return None,
    };
    Some(seq)
}

/// A célula sob o ponteiro, contando a rolagem do histórico, e o lado dela
/// em que o ponteiro está (a seleção começa ou termina no meio da letra).
fn celula_em(pos: egui::Pos2, rect: egui::Rect, letra: egui::Vec2, (colunas, linhas): (usize, usize), deslocamento: usize) -> (Point, Side) {
    let x = ((pos.x - rect.min.x - MARGEM) / letra.x).max(0.0);
    let y = ((pos.y - rect.min.y - MARGEM) / letra.y).max(0.0);
    let coluna = (x as usize).min(colunas.saturating_sub(1));
    let linha = (y as usize).min(linhas.saturating_sub(1));
    let lado = if x.fract() < 0.5 && (x as usize) < colunas { Side::Left } else { Side::Right };
    (viewport_to_point(deslocamento, Point::new(linha, Column(coluna))), lado)
}

/// Rodinha do mouse para um programa que pediu o mouse: `passos` positivos sobem.
/// Uma sequência por passo, até 10 por quadro, no formato SGR quando o programa
/// pediu (o Claude Code pede) ou no formato antigo do xterm.
fn rodinha(passos: i32, (coluna, linha): (usize, usize), sgr: bool) -> Vec<u8> {
    let botao: u8 = if passos > 0 { 64 } else { 65 };
    let um = if sgr {
        format!("\x1b[<{botao};{coluna};{linha}M").into_bytes()
    } else {
        // O formato antigo soma 32 e não passa da coluna 223.
        vec![0x1b, b'[', b'M', 32 + botao, (32 + coluna.min(223)) as u8, (32 + linha.min(223)) as u8]
    };
    um.repeat(passos.unsigned_abs().min(10) as usize)
}

/// Texto colado ou enviado com várias linhas vai como "colagem" (bracketed paste):
/// o shell e o Claude Code recebem o bloco inteiro, sem executar linha a linha.
fn colagem(texto: &str) -> Vec<u8> {
    if texto.contains('\n') { [b"\x1b[200~".as_slice(), texto.as_bytes(), b"\x1b[201~"].concat() } else { texto.as_bytes().to_vec() }
}

fn fechar_trecho(trabalho: &mut LayoutJob, trecho: &mut String, cor: Color32, fonte: &FontId) {
    if !trecho.is_empty() {
        trabalho.append(trecho, 0.0, TextFormat::simple(fonte.clone(), cor));
        trecho.clear();
    }
}

fn converter_cor(cor: Color, flags: Flags) -> Color32 {
    let base = match cor {
        Color::Spec(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(i) => cor_indexada(i),
        Color::Named(nome) => match nome as usize {
            n @ 0..=15 => cores().ansi[n],
            _ if nome == NamedColor::Background => cores().terminal_fundo,
            _ => cores().terminal_texto,
        },
    };
    // Esmaecido é a mistura com o fundo (não a transparência), e toda cor
    // passa pelo contraste mínimo: no tema claro, o azul-claro e o cinza que o
    // Claude Code escolhe para fundo escuro somiam no branco.
    let p = cores();
    let (cor, minimo) = if flags.contains(Flags::DIM) { (tema::misturar(base, p.terminal_fundo, 0.4), 3.0) } else { (base, 4.5) };
    tema::legivel(cor, p.terminal_fundo, p.terminal_texto, minimo)
}

fn cor_indexada(i: u8) -> Color32 {
    match i {
        0..=15 => cores().ansi[i as usize],
        16..=231 => {
            let n = i - 16;
            let nivel = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(nivel(n / 36), nivel((n / 6) % 6), nivel(n % 6))
        }
        _ => {
            let cinza = 8 + (i - 232) * 10;
            Color32::from_rgb(cinza, cinza, cinza)
        }
    }
}

/// Acorda a thread de rede. É um par de sockets: escrever um byte faz o
/// poll da thread voltar.
struct Despertador {
    #[cfg(any(unix, windows))]
    escrita: Option<canal::Fluxo>,
}

/// O lado que a thread de rede espera.
#[cfg(any(unix, windows))]
type Alarme = Option<canal::Fluxo>;
#[cfg(not(any(unix, windows)))]
type Alarme = ();

impl Despertador {
    #[cfg(any(unix, windows))]
    fn novo() -> (Despertador, Alarme) {
        match canal::Fluxo::pair() {
            Ok((escrita, leitura)) => {
                let _ = escrita.set_nonblocking(true);
                let _ = leitura.set_nonblocking(true);
                (Despertador { escrita: Some(escrita) }, Some(leitura))
            }
            Err(_) => (Despertador { escrita: None }, None),
        }
    }

    #[cfg(not(any(unix, windows)))]
    fn novo() -> (Despertador, Alarme) {
        (Despertador {}, ())
    }

    fn acordar(&self) {
        #[cfg(any(unix, windows))]
        if let Some(mut e) = self.escrita.as_ref() {
            use std::io::Write;
            // Cheio quer dizer que já há um aviso pendente: tanto faz.
            let _ = e.write(&[1]);
        }
    }
}

/// Roda até o programa do terminal terminar ou a conexão cair. A thread dorme
/// no poll(2) do socket e do despertador: sem saída e sem digitação, não
/// acorda nenhuma vez (antes ela acordava 200 vezes por segundo por terminal).
#[cfg(any(unix, windows))]
fn conexao(
    caminho: &str,
    intervalo: u32,
    term: Arc<Mutex<Term<Ouvinte>>>,
    recebimento: Receiver<ParaNucleo>,
    alarme: Alarme,
    ctx: &egui::Context,
    bytes: Arc<AtomicU64>,
) {
    use std::io::{ErrorKind, Read};

    let mut socket = match canal::websocket(&format!("{caminho}&intervalo={intervalo}")) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("terminal {caminho}: {e}");
            return;
        }
    };
    let Some(mut alarme) = alarme else { return };
    if socket.get_mut().set_nonblocking(true).is_err() {
        return;
    }
    let mut interpretador: Processor = Processor::new();
    let mut desenhados = 0;
    // Há mensagem na fila do tungstenite esperando o socket aceitar mais.
    let mut falta_enviar = false;
    let bloqueou = |e: &tungstenite::Error| matches!(e, tungstenite::Error::Io(e) if e.kind() == ErrorKind::WouldBlock);
    loop {
        let prontos = match aguardar(socket.get_ref(), &alarme, falta_enviar) {
            Ok(p) => p,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        if prontos.alarme {
            // A tela soltou o terminal (trocou de tarefa, fechou o agente): o
            // despertador fecha e o poll acordaria para sempre. Sai e fecha a conexão.
            if prontos.alarme_fechou {
                return;
            }
            let mut lixo = [0u8; 64];
            loop {
                match alarme.read(&mut lixo) {
                    Ok(0) => return,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            loop {
                let msg = match recebimento.try_recv() {
                    Ok(ParaNucleo::Digitacao(b)) => Message::binary(b),
                    Ok(ParaNucleo::Texto(t)) => Message::text(t),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                };
                match socket.write(msg) {
                    Ok(()) => {}
                    Err(e) if bloqueou(&e) => {}
                    Err(_) => return,
                }
            }
            falta_enviar = true;
        }
        if falta_enviar {
            match socket.flush() {
                Ok(()) => falta_enviar = false,
                Err(e) if bloqueou(&e) => {}
                Err(_) => return,
            }
        }
        if !prontos.socket {
            continue;
        }
        // Lê tudo o que já chegou e desenha uma vez só.
        let mut chegou = false;
        loop {
            match socket.read() {
                Ok(Message::Binary(dados)) => {
                    bytes.fetch_add(dados.len() as u64, Ordering::Relaxed);
                    interpretador.advance(&mut *term.lock().unwrap(), &dados);
                    chegou = true;
                    // Controle de fluxo: confirma ao núcleo o que já foi processado.
                    desenhados += dados.len();
                    if desenhados >= CONFIRMAR_A_CADA {
                        match socket.write(Message::text(format!(r#"{{"ack":{desenhados}}}"#))) {
                            Ok(()) => {}
                            Err(e) if bloqueou(&e) => {}
                            Err(_) => return,
                        }
                        falta_enviar = true;
                        desenhados = 0;
                    }
                }
                // O núcleo avisa quando o programa do terminal termina.
                Ok(Message::Text(t)) if t.contains(r#""fim":true"#) => {
                    ctx.request_repaint();
                    return;
                }
                Ok(_) => {}
                Err(e) if bloqueou(&e) => break,
                Err(_) => {
                    ctx.request_repaint();
                    return;
                }
            }
        }
        if chegou {
            ctx.request_repaint();
        }
    }
}

/// O que acordou a espera da thread de rede.
#[cfg(any(unix, windows))]
struct Prontos {
    /// Chegou dado (ou a conexão caiu) no socket do núcleo.
    socket: bool,
    /// O despertador tocou (ou fechou).
    alarme: bool,
    alarme_fechou: bool,
}

/// Dorme até o socket ter o que ler (ou aceitar escrita, com `escrever`) ou
/// o despertador tocar. Sem prazo: sem nada acontecendo, não acorda.
#[cfg(unix)]
fn aguardar(socket: &canal::Fluxo, alarme: &canal::Fluxo, escrever: bool) -> std::io::Result<Prontos> {
    use std::os::fd::AsRawFd;
    let mut fds = [
        libc::pollfd { fd: socket.as_raw_fd(), events: libc::POLLIN | if escrever { libc::POLLOUT } else { 0 }, revents: 0 },
        libc::pollfd { fd: alarme.as_raw_fd(), events: libc::POLLIN, revents: 0 },
    ];
    // SAFETY: `fds` é um vetor válido de dois pollfd durante a chamada.
    if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Prontos {
        socket: fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0,
        alarme: fds[1].revents != 0,
        alarme_fechou: fds[1].revents & (libc::POLLHUP | libc::POLLERR) != 0,
    })
}

/// No Windows o mesmo, com o WSAPoll do Winsock (o socket Unix do Windows é
/// um socket do Winsock).
#[cfg(windows)]
fn aguardar(socket: &canal::Fluxo, alarme: &canal::Fluxo, escrever: bool) -> std::io::Result<Prontos> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{POLLERR, POLLHUP, POLLRDNORM, POLLWRNORM, SOCKET_ERROR, WSAPOLLFD, WSAPoll};
    let mut fds = [
        WSAPOLLFD { fd: socket.as_raw_socket() as usize, events: POLLRDNORM | if escrever { POLLWRNORM } else { 0 }, revents: 0 },
        WSAPOLLFD { fd: alarme.as_raw_socket() as usize, events: POLLRDNORM, revents: 0 },
    ];
    // SAFETY: `fds` é um vetor válido de dois WSAPOLLFD durante a chamada.
    if unsafe { WSAPoll(fds.as_mut_ptr(), fds.len() as u32, -1) } == SOCKET_ERROR {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Prontos {
        socket: fds[0].revents & (POLLRDNORM | POLLHUP | POLLERR) != 0,
        alarme: fds[1].revents != 0,
        alarme_fechou: fds[1].revents & (POLLHUP | POLLERR) != 0,
    })
}

#[cfg(not(any(unix, windows)))]
fn conexao(caminho: &str, _: u32, _: Arc<Mutex<Term<Ouvinte>>>, recebimento: Receiver<ParaNucleo>, _: Alarme, _: &egui::Context, _: Arc<AtomicU64>) {
    // No Windows o canal ainda não existe (veja canal.rs): o que a tela mandar é descartado.
    eprintln!("terminal {caminho}: canal local ainda não implementado nesta plataforma");
    for m in recebimento.try_iter() {
        let _ = match m {
            ParaNucleo::Digitacao(b) => b.len(),
            ParaNucleo::Texto(t) => t.len(),
        };
    }
}

/// Pede uma carga de teste ao núcleo (só existe com o núcleo em modo demonstração).
pub fn pedir_carga(modo: &'static str) {
    thread::spawn(move || {
        if let Err(e) = canal::pedir("POST", &format!("/v1/demo/carga?modo={modo}")) {
            eprintln!("carga {modo}: {e}");
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A espera da thread de rede acorda com o despertador e com o socket
    /// (no Windows, pelo WSAPoll no socket Unix do Winsock).
    #[cfg(any(unix, windows))]
    #[test]
    fn a_espera_acorda_com_o_despertador_e_com_o_socket() {
        use std::io::Write;
        let (mut tocar, alarme) = canal::Fluxo::pair().unwrap();
        let (mut nucleo, socket) = canal::Fluxo::pair().unwrap();
        tocar.write_all(&[1]).unwrap();
        let p = aguardar(&socket, &alarme, false).unwrap();
        assert!(p.alarme && !p.socket && !p.alarme_fechou);
        let (mut tocar2, alarme2) = canal::Fluxo::pair().unwrap();
        nucleo.write_all(b"oi").unwrap();
        let p = aguardar(&socket, &alarme2, false).unwrap();
        assert!(p.socket && !p.alarme);
        tocar2.flush().unwrap();
    }

    #[test]
    fn uma_linha_vai_como_digitacao() {
        assert_eq!(colagem("git status"), b"git status");
    }

    #[test]
    fn varias_linhas_vao_como_um_bloco_colado() {
        // Sem o bracketed paste, cada linha seria executada separadamente.
        assert_eq!(colagem("linha um\nlinha dois"), b"\x1b[200~linha um\nlinha dois\x1b[201~");
    }

    #[test]
    fn rodinha_vai_para_o_programa_que_pediu_o_mouse() {
        assert_eq!(rodinha(1, (10, 5), true), b"\x1b[<64;10;5M");
        assert_eq!(rodinha(-2, (1, 1), true), b"\x1b[<65;1;1M\x1b[<65;1;1M");
        assert_eq!(rodinha(1, (300, 5), false), vec![0x1b, b'[', b'M', 96, 255, 37]);
        assert_eq!(rodinha(50, (1, 1), true).len(), 10 * b"\x1b[<64;1;1M".len());
    }

    #[test]
    fn selecao_comeca_na_celula_do_ponteiro() {
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(800.0, 400.0));
        let letra = egui::vec2(10.0, 20.0);
        // Coluna 2 (lado direito da letra), linha 1 da tela, sem rolagem.
        let (ponto, lado) = celula_em(egui::pos2(100.0 + MARGEM + 27.0, 50.0 + MARGEM + 25.0), rect, letra, (80, 24), 0);
        assert_eq!((ponto, lado), (Point::new(Line(1), Column(2)), Side::Right));
        // Com o histórico rolado 10 linhas, a mesma linha da tela é 10 acima na grade.
        let (ponto, _) = celula_em(egui::pos2(100.0 + MARGEM + 21.0, 50.0 + MARGEM + 25.0), rect, letra, (80, 24), 10);
        assert_eq!(ponto, Point::new(Line(-9), Column(2)));
        // Fora da grade, fica na borda.
        let (ponto, lado) = celula_em(egui::pos2(5000.0, 5000.0), rect, letra, (80, 24), 0);
        assert_eq!((ponto, lado), (Point::new(Line(23), Column(79)), Side::Right));
    }

    #[test]
    fn teclas_especiais_seguem_o_xterm() {
        use egui::{Key, Modifiers};
        let nada = Modifiers::NONE;
        let ctrl = Modifiers { ctrl: true, command: true, ..nada };
        let shift = Modifiers { shift: true, ..nada };
        let alt = Modifiers { alt: true, ..nada };
        let s = |k, m| sequencia(k, m, false).unwrap();
        assert_eq!(s(Key::R, ctrl), vec![0x12]);
        assert_eq!(s(Key::A, ctrl), vec![0x01]);
        // Ctrl+Z suspenderia o programa sem ninguém para trazê-lo de volta.
        assert_eq!(s(Key::Z, ctrl), Vec::<u8>::new());
        assert_eq!(s(Key::Tab, shift), b"\x1b[Z");
        assert_eq!(s(Key::Enter, shift), b"\x1b\r");
        assert_eq!(s(Key::Enter, ctrl), b"\x1b\r");
        assert_eq!(s(Key::ArrowRight, ctrl), b"\x1b[1;5C");
        assert_eq!(s(Key::ArrowUp, nada), b"\x1b[A");
        assert_eq!(sequencia(Key::ArrowUp, nada, true).unwrap(), b"\x1bOA");
        assert_eq!(s(Key::Delete, nada), b"\x1b[3~");
        assert_eq!(s(Key::PageUp, ctrl), b"\x1b[5;5~");
        assert_eq!(s(Key::F1, nada), b"\x1bOP");
        assert_eq!(s(Key::F12, nada), b"\x1b[24~");
        assert_eq!(s(Key::Backspace, alt), b"\x1b\x7f");
        // Letras sem Ctrl chegam como texto, não por aqui.
        assert!(sequencia(Key::A, nada, false).is_none());
    }

    #[test]
    fn cores_indexadas_seguem_a_escala_do_terminal() {
        assert_eq!(cor_indexada(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(cor_indexada(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(cor_indexada(232), Color32::from_rgb(8, 8, 8));
    }
}
