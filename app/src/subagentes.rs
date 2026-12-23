//! Os subagentes que o Claude Code abre dentro da conversa (em segundo plano
//! ou não): um painel ao lado do terminal com a lista deles e a conversa do
//! escolhido. Tudo vem do núcleo, que lê os arquivos que o Claude Code guarda.
//!
//! Com o painel fechado, nada por tempo: a lista é pedida ao focar o agente e
//! quando algo dele muda. Aberto e com um subagente rodando, é pedida a cada
//! dois segundos, como a tela Conversas faz: o arquivo cresce sem aviso.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use canal::conversa::{self, Bloco, Ferramenta};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};

use crate::dados::AgenteTela;
use crate::plano::{Marca, VAO, marca};
use crate::registro::{duracao, em_segundo_plano, texto_cortado};
use crate::tema::{self, Icone, cores, forte};
use crate::{api, conversas};

/// De quanto em quanto tempo o painel aberto acompanha quem roda.
const PASSO: f64 = 2.0;
const MENSAGENS: usize = 400;
/// Rodando e sem novidade há mais que isto, o tempo aparece em âmbar.
const QUIETO: i64 = 10 * 60;
const ALTURA_CABECA: f32 = 40.0;
const ALTURA_LINHA: f32 = 50.0;

#[derive(Default)]
struct DoAgente {
    marca: Option<Marca>,
    pedindo: bool,
    pedido_em: f64,
    lista: Vec<api::Subagente>,
    /// Quem você clicou; sem clique, o primeiro da lista.
    escolhido: Option<String>,
    papo: Option<Papo>,
    erro: Option<String>,
}

/// A conversa do subagente escolhido.
struct Papo {
    /// Como ele estava quando ela foi lida: igual, não se lê de novo.
    de: api::Subagente,
    blocos: Vec<Bloco>,
    abertos: HashSet<usize>,
}

struct Resposta {
    agente: i64,
    lista: Result<Vec<api::Subagente>, String>,
    conversa: Option<(api::Subagente, Result<Vec<api::MensagemSessao>, String>)>,
}

pub struct Subagentes {
    /// O painel está aberto; vale para todos os agentes que têm subagentes.
    aberto: bool,
    agentes: HashMap<i64, DoAgente>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

impl Default for Subagentes {
    fn default() -> Self {
        Subagentes { aberto: false, agentes: HashMap::new(), canal: mpsc::channel() }
    }
}

/// O que o painel pede à tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pedido {
    Fechar,
}

impl Subagentes {
    /// A lista e a conversa do primeiro já lidas, para as fotos.
    #[cfg(test)]
    pub fn de_teste(agente: i64, aberto: bool, lista: Vec<api::Subagente>, mensagens: &[api::MensagemSessao]) -> Subagentes {
        let mut s = Subagentes { aberto, ..Subagentes::default() };
        let conversa = lista.first().cloned().map(|de| (de, Ok(mensagens.to_vec())));
        s.guardar(Resposta { agente, lista: Ok(lista), conversa });
        // Sem núcleo, nenhum pedido sai (o erro dele apareceria na foto).
        s.agentes.get_mut(&agente).expect("acabou de entrar").pedindo = true;
        s
    }

    /// Ao trocar de perfil: as listas saem da tela, a escolha fica.
    pub fn esquecer(&mut self) {
        *self = Subagentes { aberto: self.aberto, ..Subagentes::default() };
    }

    fn lista(&self, agente: i64) -> &[api::Subagente] {
        self.agentes.get(&agente).map_or(&[], |a| &a.lista)
    }

    pub fn tem(&self, agente: i64) -> bool {
        !self.lista(agente).is_empty()
    }

    /// O painel aparece ao lado do terminal deste agente.
    pub fn a_vista(&self, agente: i64) -> bool {
        self.aberto && self.tem(agente)
    }

    pub fn abrir(&mut self, aberto: bool) {
        self.aberto = aberto;
        for a in self.agentes.values_mut() {
            a.marca = None;
        }
    }

    /// O nome do botão: com alguém rodando, quantos.
    pub fn rotulo(&self, agente: i64) -> String {
        match self.lista(agente).iter().filter(|s| s.rodando()).count() {
            0 => "Subagentes".into(),
            n => format!("Subagentes · {n}"),
        }
    }

    /// O botão que abre e fecha o painel. Devolve o clique.
    pub fn botao(&self, ui: &mut egui::Ui, agente: i64) -> bool {
        let r = tema::chip_alternar(ui, &self.rotulo(agente), self.a_vista(agente));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Subagentes"));
        r.on_hover_text("O que os agentes que o Claude Code abriu nesta conversa estão fazendo").clicked()
    }

    fn guardar(&mut self, r: Resposta) {
        let a = self.agentes.entry(r.agente).or_default();
        a.pedindo = false;
        match r.lista {
            Ok(lista) => {
                a.lista = lista;
                a.erro = None;
            }
            // Fica o que já estava; a próxima mudança pede outra vez.
            Err(e) => a.erro = Some(e),
        }
        match r.conversa {
            Some((de, Ok(mensagens))) => {
                // A mesma conversa, mais comprida: os grupos abertos continuam abertos.
                let abertos = a.papo.take().filter(|p| p.de.id == de.id).map(|p| p.abertos).unwrap_or_default();
                let blocos = conversa::blocos_da_sessao(mensagens.iter().map(|m| conversa::MensagemSessao {
                    tipo: &m.tipo,
                    texto: &m.texto,
                    nome: &m.nome,
                    argumento: &m.argumento,
                }));
                a.papo = Some(Papo { de, blocos, abertos });
            }
            Some((_, Err(e))) => a.erro = Some(e),
            None => {}
        }
    }

    /// Recebe o que chegou e pede de novo se algo mudou ou, com o painel à
    /// vista e um subagente rodando, se passou o tempo.
    pub fn acompanhar(&mut self, ctx: &egui::Context, agente: &AgenteTela, contexto: i64, agora: f64) {
        while let Ok(r) = self.canal.1.try_recv() {
            self.guardar(r);
        }
        if agente.ferramenta != "claude" {
            return;
        }
        let aberto = self.aberto;
        let a = self.agentes.entry(agente.id).or_default();
        let segue = aberto && a.lista.iter().any(|s| s.rodando());
        let marca = marca(agente, contexto);
        let mudou = a.marca.as_ref() != Some(&marca);
        if !a.pedindo && (mudou || (segue && agora - a.pedido_em >= PASSO)) {
            a.marca = Some(marca);
            a.pedindo = true;
            a.pedido_em = agora;
            let (id, escolhido, lida) = (agente.id, a.escolhido.clone(), a.papo.as_ref().map(|p| p.de.clone()));
            em_segundo_plano(&self.canal.0, ctx, move || {
                let lista = api::subagentes_do_agente(id);
                // A conversa só é lida com o painel aberto e se ela andou.
                let alvo = lista.as_ref().ok().filter(|_| aberto).and_then(|l| escolher(l, escolhido.as_deref())).cloned();
                let conversa = alvo.filter(|s| lida.as_ref() != Some(s)).map(|s| {
                    let mensagens = api::conversa_do_subagente(id, &s.id, MENSAGENS);
                    (s, mensagens)
                });
                Resposta { agente: id, lista, conversa }
            });
        }
        if segue {
            ctx.request_repaint_after(Duration::from_secs_f64(PASSO));
        }
    }

    /// Reparte o miolo do cartão entre o terminal e o painel.
    pub fn dividir(area: Rect) -> (Rect, Rect) {
        let meio = area.center().x;
        (Rect::from_min_max(area.min, pos2(meio - VAO / 2.0, area.bottom())), Rect::from_min_max(pos2(meio + VAO / 2.0, area.top()), area.max))
    }

    /// Desenha o painel em `area`: o cabeçalho, a lista e a conversa.
    pub fn mostrar(&mut self, ui: &mut egui::Ui, area: Rect, agente: i64, agora: i64) -> Option<Pedido> {
        let a = self.agentes.get_mut(&agente)?;
        let p = cores();
        let mut pedido = None;
        ui.painter().rect_filled(area, CornerRadius::same(tema::RAIO_CONTROLE), p.fundo);
        let traco = Stroke::new(1.0, p.borda.gamma_multiply(0.7));

        let cabeca = Rect::from_min_size(area.min, vec2(area.width(), ALTURA_CABECA));
        let mut filho = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("subagentes-cabeca", agente))
                .max_rect(cabeca.shrink2(vec2(14.0, 4.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        filho.label(tema::texto_forte("Subagentes", 14.0).color(p.texto));
        let rodando = a.lista.iter().filter(|s| s.rodando()).count();
        let nota = match (&a.erro, rodando) {
            (Some(e), _) => format!("não consegui atualizar: {e}"),
            (None, 0) => "nenhum rodando agora".into(),
            (None, n) => format!("{n} rodando"),
        };
        filho.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let fechar = tema::botao_icone(ui, Icone::Fechar, 26.0);
            fechar.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "fechar subagentes"));
            if fechar.on_hover_text("Fechar o painel").clicked() {
                pedido = Some(Pedido::Fechar);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(nota).size(12.0).color(p.suave)).truncate());
            });
        });
        ui.painter().hline(area.x_range(), cabeca.bottom(), traco);

        // A lista ocupa até 40% do painel; o resto é da conversa.
        let corpo = Rect::from_min_max(pos2(area.left(), cabeca.bottom() + 1.0), area.max);
        let alto = (a.lista.len() as f32 * ALTURA_LINHA + 8.0).min(corpo.height() * 0.4);
        let da_lista = Rect::from_min_size(corpo.min, vec2(corpo.width(), alto));
        let atual = escolher(&a.lista, a.escolhido.as_deref()).cloned();
        let mut clicado = None;
        let mut filho = ui.new_child(egui::UiBuilder::new().id_salt(("subagentes-lista", agente)).max_rect(da_lista.shrink2(vec2(6.0, 4.0))));
        filho.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt(("subagentes-rolagem", agente)).auto_shrink(false).show_rows(
            &mut filho,
            ALTURA_LINHA,
            a.lista.len(),
            |ui, faixa| {
                for s in &a.lista[faixa] {
                    if linha(ui, s, atual.as_ref().is_some_and(|e| e.id == s.id), agora) {
                        clicado = Some(s.id.clone());
                    }
                }
            },
        );
        ui.painter().hline(area.x_range(), da_lista.bottom(), traco);
        if clicado.is_some() {
            a.escolhido = clicado;
            // Pede a conversa dele já, sem esperar o próximo passo.
            a.marca = None;
            ui.ctx().request_repaint();
        }

        let atual = atual?;
        let mut da_conversa = Rect::from_min_max(pos2(corpo.left(), da_lista.bottom() + 1.0), corpo.max).shrink2(vec2(14.0, 4.0));
        if atual.rodando() {
            let pe = Rect::from_min_max(pos2(da_conversa.left(), da_conversa.bottom() - 24.0), da_conversa.max);
            let dica = "Para parar: no terminal, ↓ até ele e depois x";
            texto_cortado(ui.painter(), pos2(pe.left(), pe.center().y), dica, FontId::proportional(11.5), p.suave, pe.width());
            da_conversa.max.y = pe.top();
        }
        let Some(papo) = a.papo.as_mut().filter(|c| c.de.id == atual.id) else {
            ui.painter().text(da_conversa.center(), Align2::CENTER_CENTER, "Lendo a conversa…", FontId::proportional(13.0), p.suave);
            return pedido;
        };
        let mut filho = ui.new_child(egui::UiBuilder::new().id_salt(("subagente", &atual.id)).max_rect(da_conversa));
        filho.set_clip_rect(da_conversa.intersect(ui.clip_rect()));
        let mut grupo = None;
        egui::ScrollArea::vertical().id_salt(("subagente-rolagem", &atual.id)).auto_shrink(false).stick_to_bottom(true).show(&mut filho, |ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("No balão, o que o agente principal pediu a ele.").size(11.5).color(p.suave));
            ui.add_space(8.0);
            grupo = conversas::blocos(ui, &papo.blocos, &papo.abertos, false, &atual.tipo).0;
            ui.add_space(6.0);
        });
        if let Some(i) = grupo
            && !papo.abertos.remove(&i)
        {
            papo.abertos.insert(i);
        }
        pedido
    }
}

/// Os segundos Unix de agora, para contar o tempo de cada um.
pub fn agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn escolher<'a>(lista: &'a [api::Subagente], escolhido: Option<&str>) -> Option<&'a api::Subagente> {
    escolhido.and_then(|id| lista.iter().find(|s| s.id == id)).or_else(|| lista.first())
}

/// O estado em palavras e o tempo: "rodando há 14h47", "terminou em 3 min".
fn estado(s: &api::Subagente, agora: i64) -> (String, Color32) {
    let p = cores();
    let levou = duracao((s.ultima - s.inicio).max(0));
    match s.estado.as_str() {
        "rodando" => (format!("rodando há {}", duracao((agora - s.inicio).max(0))), p.ok),
        "erro" => (format!("deu erro em {levou}"), p.erro),
        "parou" => (format!("parou em {levou}"), p.suave),
        _ => (format!("terminou em {levou}"), p.suave),
    }
}

/// A segunda linha: há quanto tempo está quieto (quem roda) e o último passo.
fn detalhe(s: &api::Subagente, agora: i64) -> (Option<String>, String) {
    let quieto = agora - s.ultima;
    let aviso = (s.rodando() && quieto >= QUIETO).then(|| format!("sem novidade há {}", duracao(quieto)));
    let passo = s.passo.as_ref().map_or_else(String::new, |m| match m.tipo.as_str() {
        "ferramenta" => Ferramenta { nome: m.nome.clone(), argumento: m.argumento.clone(), resultado: Vec::new() }.resumo(),
        _ => m.texto.clone(),
    });
    (aviso, passo)
}

fn linha(ui: &mut egui::Ui, s: &api::Subagente, escolhida: bool, agora: i64) -> bool {
    let p = cores();
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA_LINHA), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("subagente {}", s.descricao)));
    tema::fundo_ao_passar(ui, &r, rect.shrink2(vec2(0.0, 1.0)), tema::RAIO_CONTROLE, escolhida);
    let (texto, cor) = estado(s, agora);
    let (y1, y2) = (rect.top() + 17.0, rect.top() + 35.0);
    ui.painter().circle_filled(pos2(rect.left() + 12.0, y1), 4.0, cor);
    let g = ui.painter().layout_no_wrap(texto, FontId::proportional(12.0), cor);
    let direita = rect.right() - 10.0 - g.size().x;
    ui.painter().galley(pos2(direita, y1 - g.size().y / 2.0), g, cor);
    let x = rect.left() + 26.0;
    let nome = if s.descricao.is_empty() { &s.tipo } else { &s.descricao };
    texto_cortado(ui.painter(), pos2(x, y1), nome, forte(13.0), p.texto, direita - x - 10.0);
    let (aviso, passo) = detalhe(s, agora);
    let mut x2 = x;
    if let Some(aviso) = aviso {
        let g = ui.painter().layout_no_wrap(aviso, FontId::proportional(12.0), p.alerta);
        let largo = g.size().x;
        ui.painter().galley(pos2(x2, y2 - g.size().y / 2.0), g, p.alerta);
        x2 += largo + 10.0;
    }
    texto_cortado(ui.painter(), pos2(x2, y2), &passo, FontId::proportional(12.0), p.suave, (rect.right() - 10.0 - x2).max(0.0));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{} · {} ferramentas usadas", s.tipo, s.ferramentas)).clicked()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn sub(id: &str, estado: &str) -> api::Subagente {
        api::Subagente { id: id.into(), estado: estado.into(), inicio: 1000, ultima: 1180, ..Default::default() }
    }

    #[test]
    fn o_painel_so_aparece_para_quem_tem_subagentes() {
        let mut s = Subagentes::de_teste(7, false, vec![sub("a", "rodando"), sub("b", "terminou")], &[]);
        assert!(s.tem(7) && !s.a_vista(7));
        s.abrir(true);
        assert!(s.a_vista(7) && !s.a_vista(8));
        assert_eq!((s.rotulo(7).as_str(), s.rotulo(8).as_str()), ("Subagentes · 1", "Subagentes"));
    }

    #[test]
    fn tempo_e_silencio() {
        let s = sub("a", "rodando");
        assert_eq!(estado(&s, 1000 + 14 * 3600 + 47 * 60).0, "rodando há 14h47");
        // Quieto há pouco não vira aviso; há muito, sim. Quem acabou, nunca.
        assert_eq!(detalhe(&s, 1200).0, None);
        assert_eq!(detalhe(&s, 1180 + 3600).0.as_deref(), Some("sem novidade há 1h00"));
        let fim = sub("b", "terminou");
        assert_eq!((estado(&fim, 99_999).0.as_str(), detalhe(&fim, 99_999).0), ("terminou em 3 min", None));
    }

    #[test]
    fn a_escolha_fica_e_sem_ela_vale_o_primeiro() {
        let lista = vec![sub("a", "rodando"), sub("b", "terminou")];
        assert_eq!(escolher(&lista, Some("b")).unwrap().id, "b");
        assert_eq!(escolher(&lista, Some("sumiu")).unwrap().id, "a");
        assert!(escolher(&[], Some("a")).is_none());
    }

    #[test]
    fn conversa_que_cresce_mantem_os_grupos_abertos() {
        let m = |tipo: &str| api::MensagemSessao { tipo: tipo.into(), texto: "x".into(), nome: "Bash".into(), ..Default::default() };
        let mut s = Subagentes::de_teste(7, true, vec![sub("a", "rodando")], &[m("voce"), m("ferramenta")]);
        s.agentes.get_mut(&7).unwrap().papo.as_mut().unwrap().abertos.insert(1);
        let resposta = |id: &str| Resposta { agente: 7, lista: Ok(vec![sub(id, "rodando")]), conversa: Some((sub(id, "rodando"), Ok(vec![m("voce")]))) };
        s.guardar(resposta("a"));
        assert_eq!(s.agentes[&7].papo.as_ref().unwrap().abertos.len(), 1);
        s.guardar(resposta("b"));
        assert!(s.agentes[&7].papo.as_ref().unwrap().abertos.is_empty());
    }
}
