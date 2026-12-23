//! O plano que o agente escreveu, lido como um documento na aba Terminal:
//! só o terminal, só o plano ou os dois lado a lado. O texto vem do núcleo
//! (o arquivo de plano do Claude Code), não do que está desenhado no
//! terminal, e aparece com o tema, a letra e a largura da leitura ("Aa").
//!
//! Nada por tempo: o plano é pedido ao focar o agente e quando algo dele
//! muda (o estado ou o contexto usado, que anda a cada resposta).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, CornerRadius, Id, Rect, RichText, pos2, vec2};

use crate::dados::{AgenteTela, EstadoAgente};
use crate::lousa::markdown::{self, Bloco};
use crate::registro::em_segundo_plano;
use crate::{api, leitura, tema};

/// O que o miolo do cartão do terminal mostra quando há um plano.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modo {
    #[default]
    Terminal,
    Plano,
    Dividida,
}

impl Modo {
    const TODOS: [Modo; 3] = [Modo::Terminal, Modo::Plano, Modo::Dividida];

    fn indice(self) -> usize {
        Modo::TODOS.iter().position(|m| *m == self).unwrap_or(0)
    }

    pub fn proximo(self) -> Modo {
        Modo::TODOS[(self.indice() + 1) % Modo::TODOS.len()]
    }
}

/// O espaço do seletor na fileira das fichas.
pub const LARGURA_MODOS: f32 = 260.0;
pub const VAO: f32 = 10.0;
const ALTURA_CABECA: f32 = 40.0;

/// O seletor Terminal, Plano e Dividida. Devolve o modo clicado.
pub fn escolher_modo(ui: &mut egui::Ui, modo: Modo) -> Option<Modo> {
    let clicado = tema::segmentado(ui, &["Terminal", "Plano", "Dividida"], modo.indice());
    clicado.map(|i| Modo::TODOS[i])
}

/// O que, ao mudar, faz o plano (e a conversa, em `copiar`) ser pedido de novo.
pub type Marca = (bool, EstadoAgente, String, i64);

pub fn marca(agente: &AgenteTela, contexto: i64) -> Marca {
    (agente.ativo, agente.estado, agente.desde_em.clone(), contexto)
}

#[derive(Default)]
struct DoAgente {
    marca: Option<Marca>,
    pedindo: bool,
    /// A última `vez` que o núcleo contou; sem ela, ainda não houve resposta.
    vez: Option<u32>,
    /// O agente mostrou um plano que ainda não apareceu na tela.
    abrir: bool,
    plano: api::PlanoAgente,
    lido: Option<leitura::Guardada>,
}

type Resposta = (i64, Result<api::PlanoAgente, String>);

pub struct Planos {
    /// Vale para todos os agentes; sem plano, aparece o terminal.
    pub modo: Modo,
    agentes: HashMap<i64, DoAgente>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

impl Default for Planos {
    fn default() -> Self {
        Planos { modo: Modo::default(), agentes: HashMap::new(), canal: mpsc::channel() }
    }
}

impl Planos {
    /// Um plano já lido, para as fotos.
    #[cfg(test)]
    pub fn de_teste(agente: i64, modo: Modo, texto: &str) -> Planos {
        let mut p = Planos { modo, ..Planos::default() };
        p.guardar(agente, api::PlanoAgente { tem: true, texto: texto.into(), quando: "09:11".into(), cortado: false, vez: 0 });
        p
    }

    /// Ao trocar de perfil: os planos saem da tela, a escolha fica.
    pub fn esquecer(&mut self) {
        *self = Planos { modo: self.modo, ..Planos::default() };
    }

    pub fn tem(&self, agente: i64) -> bool {
        self.agentes.get(&agente).is_some_and(|a| a.plano.tem)
    }

    /// O plano está no lugar do terminal do agente.
    pub fn so_o_plano(&self, agente: i64) -> bool {
        self.modo == Modo::Plano && self.tem(agente)
    }

    fn guardar(&mut self, agente: i64, plano: api::PlanoAgente) {
        let a = self.agentes.entry(agente).or_default();
        // O plano que já estava lá ao abrir a tela não muda o que você escolheu.
        a.abrir |= a.vez.is_some_and(|antes| antes != plano.vez) && plano.vez > 0;
        a.vez = Some(plano.vez);
        if a.plano != plano {
            a.plano = plano;
            a.lido = None;
        }
    }

    /// O agente usou a ferramenta do plano: pede o texto de novo já.
    pub fn mudou(&mut self, agente: i64, abrir: bool) {
        let a = self.agentes.entry(agente).or_default();
        a.marca = None;
        a.abrir |= abrir;
    }

    /// Um plano novo, com só o terminal à vista, divide a tela: o teclado
    /// continua no terminal.
    fn abrir_o_novo(&mut self, agente: i64) {
        let Some(a) = self.agentes.get_mut(&agente) else { return };
        // Antes da resposta, ainda é o plano antigo que está aqui.
        if a.abrir && a.plano.tem && !a.pedindo {
            a.abrir = false;
            if self.modo == Modo::Terminal {
                self.modo = Modo::Dividida;
            }
        }
    }

    /// Recebe o que chegou e pede de novo se algo do agente mudou.
    pub fn acompanhar(&mut self, ctx: &egui::Context, agente: &AgenteTela, contexto: i64) {
        while let Ok((id, resposta)) = self.canal.1.try_recv() {
            // Sem resposta, fica o plano que já estava; a próxima mudança pede outra vez.
            if let Some(a) = self.agentes.get_mut(&id) {
                a.pedindo = false;
            }
            if let Ok(plano) = resposta {
                self.guardar(id, plano);
            }
        }
        if agente.ferramenta != "claude" {
            return;
        }
        let marca = marca(agente, contexto);
        let a = self.agentes.entry(agente.id).or_default();
        if !a.pedindo && a.marca.as_ref() != Some(&marca) {
            a.marca = Some(marca);
            a.pedindo = true;
            let id = agente.id;
            em_segundo_plano(&self.canal.0, ctx, move || (id, api::plano_do_agente(id)));
        }
        self.abrir_o_novo(agente.id);
    }

    /// Reparte o miolo do cartão: onde vai o terminal e onde vai o plano.
    pub fn dividir(&self, agente: i64, area: Rect) -> (Option<Rect>, Option<Rect>) {
        match self.modo {
            _ if !self.tem(agente) => (Some(area), None),
            Modo::Terminal => (Some(area), None),
            Modo::Plano => (None, Some(area)),
            Modo::Dividida => {
                let meio = area.center().x;
                (
                    Some(Rect::from_min_max(area.min, pos2(meio - VAO / 2.0, area.bottom()))),
                    Some(Rect::from_min_max(pos2(meio + VAO / 2.0, area.top()), area.max)),
                )
            }
        }
    }

    /// Desenha o plano em `area`: o cabeçalho e o documento.
    pub fn mostrar(&mut self, ui: &mut egui::Ui, area: Rect, agente: i64) {
        let Some(a) = self.agentes.get_mut(&agente) else { return };
        // O cabeçalho é do app; o tema da leitura vale do documento para baixo.
        let p = tema::cores();
        let raio = tema::RAIO_CONTROLE;
        ui.painter().rect_filled(area, CornerRadius::same(raio), p.fundo);
        let cabeca = Rect::from_min_size(area.min, vec2(area.width(), ALTURA_CABECA));
        let mut filho = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("plano-cabeca", agente))
                .max_rect(cabeca.shrink2(vec2(14.0, 4.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        filho.label(tema::texto_forte("Plano", 14.0).color(p.texto));
        // De hoje vem só a hora; de outro dia, a data também ("21/12 18:40").
        let mut nota = match a.plano.quando.as_str() {
            "" => String::new(),
            q if q.contains('/') => format!("atualizado em {q}"),
            q => format!("atualizado às {q}"),
        };
        if a.plano.cortado {
            nota.push_str(" · só o começo, o plano é longo demais");
        }
        filho.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tema::botao_secundario(ui, "Copiar").on_hover_text("Copiar o plano em markdown").clicked() {
                ui.ctx().copy_text(a.plano.texto.clone());
            }
            leitura::botao_tema(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(nota).size(12.0).color(p.suave)).truncate());
            });
        });
        ui.painter().hline(area.x_range(), cabeca.bottom(), egui::Stroke::new(1.0, p.borda.gamma_multiply(0.7)));

        let corpo = Rect::from_min_max(pos2(area.left(), cabeca.bottom() + 1.0), area.max);
        let largura = leitura::largura_do_texto(corpo.width());
        let chave = leitura::chave(largura, 0);
        let doc = match &a.lido {
            Some((k, d)) if *k == chave => d.clone(),
            _ => {
                let d = Arc::new(leitura::compor(ui.painter(), &blocos(&a.plano.texto), leitura::paleta(), largura, leitura::letra(), &|_, _| None));
                a.lido = Some((chave, d.clone()));
                d
            }
        };
        let cantos = CornerRadius { nw: 0, ne: 0, sw: raio, se: raio };
        leitura::mostrar(ui, corpo, &doc, Id::new(("plano", agente)), cantos, 0.0, &mut |_, _, _| {});
    }
}

/// O plano lido como documento. Um diagrama fica como código: desenhá-lo
/// pede o Chrome sem janela, que aqui não compensa.
fn blocos(texto: &str) -> Vec<Bloco> {
    markdown::ler_documento(texto)
        .into_iter()
        .map(|b| match b {
            Bloco::Diagrama { texto, .. } => Bloco::Codigo(texto),
            b => b,
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sem_plano_o_terminal_fica_inteiro() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1010.0, 500.0));
        let mut p = Planos::de_teste(7, Modo::Plano, "# Cupom");
        assert_eq!(p.dividir(7, area), (None, Some(area)));
        assert!(p.so_o_plano(7));
        // O modo vale para todos, mas só muda a tela de quem tem plano.
        assert_eq!(p.dividir(8, area), (Some(area), None));
        assert!(!p.so_o_plano(8));
        p.modo = Modo::Dividida;
        let (t, d) = p.dividir(7, area);
        assert_eq!((t.unwrap().width(), d.unwrap().width()), (500.0, 500.0));
        assert_eq!(d.unwrap().left() - t.unwrap().right(), VAO);
        // O agente ficou sem plano (outra conversa): volta ao terminal.
        p.guardar(7, api::PlanoAgente::default());
        assert_eq!(p.dividir(7, area), (Some(area), None));
    }

    #[test]
    fn plano_mostrado_pelo_agente_divide_a_tela() {
        let plano = |vez| api::PlanoAgente { tem: true, texto: "# Cupom".into(), vez, ..Default::default() };
        let mut p = Planos::default();
        // O plano de antes, ao abrir a tela: fica o terminal.
        p.guardar(7, plano(1));
        p.abrir_o_novo(7);
        assert_eq!(p.modo, Modo::Terminal);
        // Um plano novo na conversa.
        p.guardar(7, plano(2));
        p.abrir_o_novo(7);
        assert_eq!(p.modo, Modo::Dividida);
        // Voltou ao terminal: uma correção não muda; mostrar de novo, sim.
        p.modo = Modo::Terminal;
        p.mudou(7, false);
        p.guardar(7, plano(2));
        p.abrir_o_novo(7);
        assert_eq!(p.modo, Modo::Terminal);
        p.mudou(7, true);
        p.abrir_o_novo(7);
        assert_eq!(p.modo, Modo::Dividida);
        // Quem escolheu só o plano continua com ele.
        p.modo = Modo::Plano;
        p.mudou(7, true);
        p.abrir_o_novo(7);
        assert_eq!(p.modo, Modo::Plano);
    }

    #[test]
    fn o_atalho_da_a_volta_nos_modos() {
        assert_eq!(Modo::Terminal.proximo(), Modo::Plano);
        assert_eq!(Modo::Plano.proximo(), Modo::Dividida);
        assert_eq!(Modo::Dividida.proximo(), Modo::Terminal);
    }

    #[test]
    fn diagrama_vira_codigo() {
        assert!(matches!(blocos("```mermaid\nflowchart LR\n```").as_slice(), [Bloco::Codigo(t)] if t.contains("flowchart")));
    }
}
