//! O terminal em tela cheia: a janela vai para a tela cheia e nela ficam só o
//! terminal em foco, a caixa de mensagem e uma faixa fina em cima, com as
//! setas que passam entre as tarefas com agente (as mesmas do Alt+→/←).
//!
//! Vale enquanto a tela é a aba Terminal de uma tarefa: trocar de tarefa
//! continua na tela cheia; ir para outra aba ou outra tela sai dela.

use eframe::egui::{self, Key, Modifiers, Rect, RichText, pos2, vec2};

use super::{Colmeia, Tela, tarefa::Aba, vizinho};
use crate::dados::AgenteTela;
use crate::plano;
use crate::tema::{self, cores, texto_forte};

/// Altura da faixa de cima.
const ALTURA_FAIXA: f32 = 32.0;

/// O estado da tela cheia do terminal.
#[derive(Default)]
pub struct TerminalCheio {
    pub ligado: bool,
    /// A janela já estava em tela cheia antes: ao sair, ela fica como estava.
    janela_antes: bool,
}

/// O que foi clicado na faixa de cima.
#[derive(Clone, Copy, PartialEq)]
enum Clique {
    Passo(isize),
    /// O terminal, o plano ou os dois (sem as fichas, o seletor fica aqui).
    Modo(plano::Modo),
    /// Abre ou fecha o painel dos subagentes.
    Subagentes,
    Sair,
}

impl Colmeia {
    pub(super) fn entrar_no_terminal_cheio(&mut self, ctx: &egui::Context) {
        if self.terminal_cheio.ligado {
            return;
        }
        let janela_antes = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if !janela_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        self.abelha.resumo_aberto = false;
        self.terminal_cheio = TerminalCheio { ligado: true, janela_antes };
        ctx.request_repaint();
    }

    pub(super) fn sair_do_terminal_cheio(&mut self, ctx: &egui::Context) {
        if !self.terminal_cheio.ligado {
            return;
        }
        if !self.terminal_cheio.janela_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.terminal_cheio = TerminalCheio::default();
        ctx.request_repaint();
    }

    /// F11 entra e sai. Só na aba Terminal: nas outras telas a tecla não é nossa.
    pub(super) fn atalho_do_terminal_cheio(&mut self, ctx: &egui::Context) {
        let Tela::Tarefa { id, foco } = self.tela else { return };
        if foco == 0 || !self.na_aba(id, Aba::Terminal) || !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11)) {
            return;
        }
        if self.terminal_cheio.ligado {
            self.sair_do_terminal_cheio(ctx);
        } else {
            self.entrar_no_terminal_cheio(ctx);
        }
    }

    /// A tela mudou para algo que não é o terminal de uma tarefa (ou o resumo
    /// da abelha foi pedido, e ele abre ao lado da barra lateral): sai.
    pub(super) fn conferir_terminal_cheio(&mut self, ctx: &egui::Context) {
        let no_terminal = matches!(self.tela, Tela::Tarefa { id, .. } if self.na_aba(id, Aba::Terminal));
        if !no_terminal || self.abelha.resumo_aberto {
            self.sair_do_terminal_cheio(ctx);
        }
    }

    /// A próxima (1) ou a anterior (-1) tarefa com agente, dando a volta.
    pub(super) fn tarefa_vizinha(&self, id: i64, passo: isize) -> Option<i64> {
        vizinho(&self.tarefas_com_terminal(id), id, passo).filter(|outra| *outra != id)
    }

    /// O painel da tarefa em tela cheia: a faixa e o terminal.
    pub(super) fn painel_terminal_cheio(&mut self, ui: &mut egui::Ui, id: i64, foco: i64, agentes: &[AgenteTela], pasta: &str, agora: f64) {
        let ctx = ui.ctx().clone();
        // Ctrl+Esc volta um nível: aqui, da tela cheia para a tarefa.
        let tecla = ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Escape));
        let clique = self.faixa_do_terminal_cheio(ui, id, foco, agentes);
        ui.add_space(6.0);
        self.pedidos_de_consulta(ui, id, agentes, agora);
        self.aba_terminal(ui, id, foco, agentes, pasta, agora);
        match clique {
            Some(Clique::Passo(passo)) => {
                if let Some(outra) = self.tarefa_vizinha(id, passo) {
                    self.abrir_tarefa(outra, None);
                    ctx.request_repaint();
                }
            }
            Some(Clique::Modo(modo)) => self.mudar_modo_do_plano(modo),
            Some(Clique::Subagentes) => self.abrir_subagentes(!self.subagentes.a_vista(foco)),
            Some(Clique::Sair) => {
                self.sair_do_terminal_cheio(&ctx);
                // O clique tirou o teclado do terminal: ele volta.
                self.foco_pendente = (foco != 0).then_some(foco);
            }
            None if tecla => self.sair_do_terminal_cheio(&ctx),
            None => {}
        }
    }

    fn faixa_do_terminal_cheio(&self, ui: &mut egui::Ui, id: i64, foco: i64, agentes: &[AgenteTela]) -> Option<Clique> {
        let p = cores();
        let tarefa = self.modelo.tarefas.iter().find(|t| t.id == id)?;
        let lista = self.tarefas_com_terminal(id);
        let titulo = |id: Option<i64>| id.and_then(|id| self.modelo.tarefas.iter().find(|t| t.id == id)).map(|t| t.titulo.clone());
        let mut clique = None;
        let (faixa, _) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA_FAIXA), egui::Sense::hover());

        // À direita, a saída; o que sobra é da tarefa.
        let mut direita =
            ui.new_child(egui::UiBuilder::new().id_salt("cheio-direita").max_rect(faixa).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let sair = tema::botao_secundario(&mut direita, "Sair da tela cheia");
        sair.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Sair da tela cheia"));
        if sair.on_hover_text("F11 ou Ctrl+Esc").clicked() {
            clique = Some(Clique::Sair);
        }
        if agentes.len() == 1 && self.planos.tem(foco) {
            direita.add_space(8.0);
            if let Some(modo) = plano::escolher_modo(&mut direita, self.planos.modo) {
                clique = Some(Clique::Modo(modo));
            }
        }
        if agentes.len() == 1 && self.subagentes.tem(foco) {
            direita.add_space(8.0);
            if self.subagentes.botao(&mut direita, foco) {
                clique = Some(Clique::Subagentes);
            }
        }
        let fim = direita.min_rect().left() - 12.0;

        let esquerda = Rect::from_min_max(faixa.min, pos2(fim, faixa.bottom()));
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("cheio-esquerda").max_rect(esquerda).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let ha_outras = lista.len() > 1;
        let mut seta = |ui: &mut egui::Ui, icone, passo, nome: &'static str, tecla: &str| {
            let r = tema::botao_icone_com(ui, icone, 28.0, ha_outras);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ha_outras, nome));
            let dica = match titulo(self.tarefa_vizinha(id, passo)) {
                Some(t) => format!("{t} ({tecla})"),
                None => "Nenhuma outra tarefa com agente".to_string(),
            };
            if r.on_hover_text(dica).clicked() {
                clique = Some(Clique::Passo(passo));
            }
        };
        seta(&mut ui, tema::Icone::Anterior, -1, "tarefa anterior", "Alt+←");
        if ha_outras {
            let onde = lista.iter().position(|t| *t == id).unwrap_or(0) + 1;
            ui.label(RichText::new(format!("{onde} de {}", lista.len())).size(12.5).color(p.suave));
        }
        seta(&mut ui, tema::Icone::Proximo, 1, "próxima tarefa", "Alt+→");
        ui.add_space(8.0);

        // Com um agente só não há fichas: o estado dele vem aqui. O título é o que se corta.
        let estado = agentes.iter().find(|a| a.id == foco).filter(|_| agentes.len() == 1 && !self.demo);
        let texto = estado.map(|a| format!("{} · {}", a.nome_com_papel(), a.texto_estado()));
        let numero = format!("#{id}");
        let fonte = egui::FontId::proportional(12.5);
        let medir = |t: &str| ui.painter().layout_no_wrap(t.to_owned(), fonte.clone(), p.texto).size().x + ui.spacing().item_spacing.x;
        let reservado = medir(&tarefa.projeto) + medir(&numero) + texto.as_deref().map_or(0.0, |t| medir(t) + 22.0) + 12.0;
        let livre = (ui.available_width() - reservado).max(80.0);
        let largura = ui.painter().layout_no_wrap(tarefa.titulo.clone(), tema::forte(14.5), p.texto).size().x + 2.0;
        ui.allocate_ui(vec2(largura.min(livre), 24.0), |ui| {
            ui.add(egui::Label::new(texto_forte(&tarefa.titulo, 14.5).color(p.texto)).truncate());
        });
        ui.label(RichText::new(numero).size(12.5).color(p.suave));
        ui.label(RichText::new(&tarefa.projeto).size(12.5).color(p.suave));
        if let (Some(a), Some(texto)) = (estado, texto) {
            let visual = a.visual();
            let (ponto, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
            tema::ponto(ui.painter(), ponto.center(), 3.5, visual);
            ui.add(egui::Label::new(RichText::new(texto).size(12.5).color(if visual.espera_voce() { p.alerta } else { p.suave })).truncate());
        }
        clique
    }
}
