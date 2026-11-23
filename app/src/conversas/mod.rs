//! A aba Conversas: todas as tarefas do recorte numa lista à esquerda e, à
//! direita, a conversa com o agente da tarefa escolhida, lida das últimas
//! linhas do terminal dele (como a abelha fixa faz) e escrita pela mesma
//! caixa de mensagem do painel da tarefa, que a tela principal desenha no
//! lugar que esta aba devolve. Dá para começar uma conversa nova (um agente
//! novo ou uma conversa guardada do Claude Code) e uma tarefa nova sem sair
//! daqui.
//!
//! A conversa é pedida ao núcleo a cada segundo só enquanto a aba está na
//! tela e o agente roda; parado, uma vez. Nada mais roda por tempo.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};

use canal::conversa::{self, Bloco, Ferramenta};
use eframe::egui::{self, Align2, CornerRadius, FontFamily, FontId, Id, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::api;
use crate::dados::{AgenteTela, Coluna, Tarefa};
use crate::registro::{self, em_segundo_plano, texto_cortado};
use crate::tema::{self, cores, forte};

mod frase;
use frase::{altura_das_partes, desenhar_partes, largura_das_partes, montar_frase};

/// Quantas linhas do terminal viram a conversa (o máximo que o núcleo dá).
const LINHAS: usize = 200;
/// De quanto em quanto tempo a conversa é pedida, com o agente rodando.
const PASSO: f64 = 1.0;
const LARGURA_LISTA: f32 = 320.0;
/// A conversa é uma coluna de leitura no meio do painel: mais larga que
/// isso, a linha fica longa demais para ler.
const LARGURA_CONVERSA: f32 = 900.0;
const VAO: f32 = 12.0;
const LINHA_TAREFA: f32 = 54.0;
const ALTURA_CABECA: f32 = 66.0;
/// A margem de dentro da lista (a mesma das colunas da aba Arquivos) e a
/// da conversa, mais folgada por ser texto corrido.
const MARGEM_LISTA: f32 = 12.0;
const MARGEM: f32 = 16.0;
const NORMAL: f32 = 13.5;
const PEQUENA: f32 = 12.0;
const MIUDA: f32 = 11.0;

/// O que a aba pede à tela principal.
pub enum Acao {
    NovaTarefa,
    /// Abrir o diálogo de agente na tarefa; `retomar` já escolhe a última
    /// conversa guardada do Claude Code.
    NovoAgente { tarefa: i64, retomar: bool },
    /// Ligar de novo um agente parado.
    Iniciar(i64),
    AbrirTarefa(i64),
    /// O microfone da caixa de mensagem foi clicado (o ditado é da tela principal).
    Microfone(i64),
}

/// Onde a tela principal desenha a caixa de mensagem (a do painel da
/// tarefa), e para quem ela escreve.
pub struct Caixa {
    pub rect: Rect,
    pub tarefa: i64,
    pub foco: i64,
}

#[derive(Default)]
pub struct Saida {
    pub acoes: Vec<Acao>,
    pub caixa: Option<Caixa>,
}

/// A conversa aberta com um agente: as últimas linhas do terminal dele,
/// já interpretadas em blocos.
struct Papo {
    agente: i64,
    linhas: Vec<String>,
    blocos: Vec<Bloco>,
    /// Os grupos de ferramentas abertos (o índice do bloco).
    abertos: HashSet<usize>,
    rodando: bool,
    pedindo: bool,
    ultimo_pedido: f64,
    /// Já veio uma resposta (antes dela, "Lendo a conversa…").
    lido: bool,
    erro: Option<String>,
}

enum Resposta {
    Texto(i64, Result<api::TextoAgente, String>),
    Entrada(Result<(), String>),
}

pub struct Conversas {
    pub escolhida: Option<i64>,
    busca: String,
    papo: Option<Papo>,
    /// Um envio está a caminho do núcleo.
    enviando: bool,
    erro_envio: Option<String>,
    /// A tarefa escolhida acabou de mudar: a lista rola até ela uma vez.
    rolar_ate: Option<i64>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

impl Default for Conversas {
    fn default() -> Self {
        Conversas { escolhida: None, busca: String::new(), papo: None, enviando: false, erro_envio: None, rolar_ate: None, canal: mpsc::channel() }
    }
}

/// Em que grupo da lista a tarefa entra, na ordem em que os grupos aparecem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Grupo {
    EsperaVoce,
    ComAgente,
    Parada,
    Concluida,
}

impl Grupo {
    fn titulo(self) -> &'static str {
        match self {
            Grupo::EsperaVoce => "Esperam você",
            Grupo::ComAgente => "Com agente rodando",
            Grupo::Parada => "Paradas",
            Grupo::Concluida => "Concluídas",
        }
    }
}

fn grupo_da(t: &Tarefa) -> Grupo {
    if t.coluna == Coluna::Concluido {
        Grupo::Concluida
    } else if t.motivo.is_some() || t.coluna == Coluna::AguardandoVoce {
        Grupo::EsperaVoce
    } else if t.agentes.iter().any(|a| a.ativo) {
        Grupo::ComAgente
    } else {
        Grupo::Parada
    }
}

/// O agente da conversa: o que roda; sem nenhum rodando, o último.
fn agente_da(t: &Tarefa) -> Option<&AgenteTela> {
    t.agentes.iter().find(|a| a.ativo).or_else(|| t.agentes.last())
}

/// Uma linha da lista: um cabeçalho de grupo ou uma tarefa.
enum Fileira {
    Grupo(Grupo),
    Tarefa(usize),
}

impl Conversas {
    /// A tela com uma conversa já lida, para as fotos (nada é pedido ao núcleo).
    #[cfg(test)]
    pub fn de_teste(escolhida: i64, agente: i64, linhas: Vec<String>, rodando: bool) -> Conversas {
        let blocos = conversa::interpretar(&linhas);
        Conversas {
            escolhida: Some(escolhida),
            papo: Some(Papo { agente, linhas, blocos, abertos: HashSet::new(), rodando, pedindo: false, ultimo_pedido: f64::MAX, lido: true, erro: None }),
            ..Conversas::default()
        }
    }

    /// Escolhe a tarefa (ao criar uma ou um agente a partir daqui).
    pub fn escolher(&mut self, tarefa: i64) {
        if self.escolhida != Some(tarefa) {
            self.escolhida = Some(tarefa);
            self.rolar_ate = Some(tarefa);
        }
    }

    /// Manda a mensagem da caixa ao agente, numa thread.
    pub fn enviar(&mut self, ctx: &egui::Context, agente: i64, texto: String) {
        self.enviando = true;
        self.erro_envio = None;
        em_segundo_plano(&self.canal.0, ctx, move || Resposta::Entrada(api::entrada_do_agente(agente, &texto, true)));
        self.pedir_logo();
    }

    fn escolher_opcao(&mut self, ctx: &egui::Context, agente: i64, n: u8) {
        self.erro_envio = None;
        em_segundo_plano(&self.canal.0, ctx, move || Resposta::Entrada(api::entrada_do_agente(agente, &n.to_string(), false)));
        self.pedir_logo();
    }

    /// A próxima leitura da conversa sai no próximo quadro.
    fn pedir_logo(&mut self) {
        if let Some(p) = self.papo.as_mut() {
            p.ultimo_pedido = f64::MIN;
        }
    }

    fn receber(&mut self) {
        while let Ok(r) = self.canal.1.try_recv() {
            match r {
                Resposta::Texto(agente, r) => {
                    let Some(p) = self.papo.as_mut().filter(|p| p.agente == agente) else { continue };
                    p.pedindo = false;
                    p.lido = true;
                    match r {
                        Ok(t) => {
                            if p.linhas != t.linhas {
                                p.blocos = conversa::interpretar(&t.linhas);
                                p.linhas = t.linhas;
                            }
                            p.rodando = t.rodando;
                            p.erro = None;
                        }
                        Err(e) => p.erro = Some(e),
                    }
                }
                Resposta::Entrada(r) => {
                    self.enviando = false;
                    if let Err(e) = r {
                        self.erro_envio = Some(e);
                    }
                }
            }
        }
    }

    /// Mantém a conversa do agente da tarefa escolhida: troca de agente,
    /// pede as linhas (de tempos em tempos, com ele rodando) e pede o
    /// próximo quadro enquanto houver o que acompanhar.
    fn acompanhar(&mut self, ctx: &egui::Context, agente: Option<&AgenteTela>, agora: f64) {
        let Some(a) = agente else {
            self.papo = None;
            return;
        };
        if self.papo.as_ref().is_none_or(|p| p.agente != a.id) {
            self.papo = Some(Papo {
                agente: a.id,
                linhas: Vec::new(),
                blocos: Vec::new(),
                abertos: HashSet::new(),
                rodando: a.ativo,
                pedindo: false,
                ultimo_pedido: f64::MIN,
                lido: false,
                erro: None,
            });
        }
        let Some(p) = self.papo.as_mut() else { return };
        let acompanha = p.rodando || a.ativo;
        let vence = agora - p.ultimo_pedido >= PASSO;
        if !p.pedindo && ((acompanha && vence) || !p.lido || p.ultimo_pedido == f64::MIN) {
            p.pedindo = true;
            p.ultimo_pedido = agora;
            let agente = a.id;
            em_segundo_plano(&self.canal.0, ctx, move || Resposta::Texto(agente, api::texto_do_agente(agente, LINHAS)));
        }
        if acompanha {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(PASSO));
        }
    }

    /// Desenha a aba em `area`. `rotulos` traz o nome do projeto por id fora
    /// da visão de um projeto só; `altura_caixa` é quanto a caixa de
    /// mensagem precisa (a tela principal a desenha no `Saida::caixa`).
    #[allow(clippy::too_many_arguments)]
    pub fn mostrar(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        tarefas: &[Tarefa],
        no_escopo: &HashSet<i64>,
        rotulos: Option<&HashMap<i64, String>>,
        pode_mudar: bool,
        altura_caixa: f32,
        agora: f64,
        com_lista: bool,
    ) -> Saida {
        self.receber();
        let mut saida = Saida::default();
        // A escolhida precisa existir; sumiu (removida), nenhuma.
        if let Some(id) = self.escolhida
            && !tarefas.iter().any(|t| t.id == id)
        {
            self.escolhida = None;
        }
        // Com o painel da barra lateral aberto, a lista das conversas fica
        // nele e a conversa toma o painel inteiro; recolhido, a lista vem aqui.
        let direita = if com_lista {
            let lista = Rect::from_min_size(area.min, vec2(LARGURA_LISTA.min(area.width() * 0.36), area.height()));
            painel(ui, lista);
            self.lista(ui, lista, tarefas, no_escopo, rotulos);
            Rect::from_min_max(pos2(lista.right() + VAO, area.top()), area.max)
        } else {
            area
        };
        painel(ui, direita);
        match self.escolhida.and_then(|id| tarefas.iter().find(|t| t.id == id)) {
            Some(t) => {
                let agente = agente_da(t);
                self.acompanhar(ui.ctx(), agente, agora);
                self.conversa(ui, direita, t, agente, rotulos, pode_mudar, altura_caixa, &mut saida);
            }
            None => {
                self.papo = None;
                let ha = tarefas.iter().any(|t| no_escopo.contains(&t.projeto_id));
                self.sem_escolha(ui, direita, ha, com_lista, pode_mudar, &mut saida);
            }
        }
        saida
    }

    // A lista

    fn lista(&mut self, ui: &mut egui::Ui, rect: Rect, tarefas: &[Tarefa], no_escopo: &HashSet<i64>, rotulos: Option<&HashMap<i64, String>>) {
        let p = cores();
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("conversas-lista").max_rect(rect.shrink(MARGEM_LISTA)).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.set_clip_rect(rect.shrink(2.0));
        let campo = ui.add(
            egui::TextEdit::singleline(&mut self.busca)
                .id(Id::new("conversas-busca"))
                .hint_text("Buscar tarefa")
                .desired_width(ui.available_width())
                .margin(egui::Margin::symmetric(10, 7)),
        );
        if campo.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.busca.clear();
        }
        ui.add_space(10.0);
        let termo = self.busca.trim().to_lowercase();
        let mut indices: Vec<usize> = tarefas
            .iter()
            .enumerate()
            .filter(|(_, t)| no_escopo.contains(&t.projeto_id) && (termo.is_empty() || t.titulo.to_lowercase().contains(&termo)))
            .map(|(i, _)| i)
            .collect();
        indices.sort_by_key(|&i| (grupo_da(&tarefas[i]), std::cmp::Reverse(tarefas[i].id)));
        let mut fileiras: Vec<Fileira> = Vec::with_capacity(indices.len() + 4);
        let mut grupo_atual = None;
        for i in indices {
            let g = grupo_da(&tarefas[i]);
            if grupo_atual != Some(g) {
                fileiras.push(Fileira::Grupo(g));
                grupo_atual = Some(g);
            }
            fileiras.push(Fileira::Tarefa(i));
        }
        if fileiras.is_empty() {
            let texto = if termo.is_empty() { "Nenhuma tarefa por aqui ainda." } else { "Nenhuma tarefa com esse nome." };
            ui.label(egui::RichText::new(texto).size(12.5).color(p.suave));
            return;
        }
        let mut escolher = None;
        let rolar_ate = self.rolar_ate.take();
        egui::ScrollArea::vertical().id_salt("conversas-rolagem").auto_shrink(false).show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
            for f in &fileiras {
                match *f {
                    Fileira::Grupo(g) => {
                        let (rect, _) = ui.allocate_exact_size(vec2(largura, 28.0), Sense::hover());
                        ui.painter().text(pos2(rect.left() + 4.0, rect.bottom() - 8.0), Align2::LEFT_BOTTOM, g.titulo().to_uppercase(), tema::fonte_secao(), p.suave);
                    }
                    Fileira::Tarefa(i) => {
                        let t = &tarefas[i];
                        let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA_TAREFA), Sense::click());
                        if rolar_ate == Some(t.id) {
                            ui.scroll_to_rect(rect, None);
                        }
                        let escolhida = self.escolhida == Some(t.id);
                        if escolhida {
                            ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), tema::fundo_escolhido());
                        } else if r.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), p.realce);
                        }
                        linha_da_tarefa(ui.painter(), rect, t, rotulos);
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            escolher = Some(t.id);
                        }
                    }
                }
            }
        });
        if let Some(id) = escolher {
            self.escolhida = Some(id);
            self.erro_envio = None;
        }
    }

    // O lado da conversa

    #[allow(clippy::too_many_arguments)]
    fn conversa(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        t: &Tarefa,
        agente: Option<&AgenteTela>,
        rotulos: Option<&HashMap<i64, String>>,
        pode_mudar: bool,
        altura_caixa: f32,
        saida: &mut Saida,
    ) {
        let p = cores();
        self.cabeca(ui, rect, t, agente, rotulos, pode_mudar, saida);
        let Some(a) = agente else {
            self.sem_agente(ui, rect, t, pode_mudar, saida);
            return;
        };
        // A caixa de mensagem no pé; acima dela, a conversa.
        let largura = (rect.width() - 2.0 * MARGEM).min(LARGURA_CONVERSA);
        let x0 = rect.center().x - largura / 2.0;
        let caixa = Rect::from_min_max(pos2(x0, rect.bottom() - MARGEM - altura_caixa), pos2(x0 + largura, rect.bottom() - MARGEM));
        let corpo = Rect::from_min_max(pos2(x0, rect.top() + ALTURA_CABECA + 6.0), pos2(x0 + largura, caixa.top() - 10.0));
        let mut clicado = None;
        let mut opcao = None;
        let Some(papo) = self.papo.as_ref() else { return };
        if papo.blocos.is_empty() {
            let texto = match (&papo.erro, papo.lido, papo.rodando) {
                (Some(e), _, _) => format!("Não consegui ler a conversa: {e}"),
                (None, false, _) => "Lendo a conversa…".to_string(),
                (None, true, true) => "Esperando o agente escrever…".to_string(),
                (None, true, false) => "O agente parou. Retome a conversa para continuar por aqui.".to_string(),
            };
            let cor = if papo.erro.is_some() { p.erro } else { p.suave };
            let g = ui.painter().layout(texto, FontId::proportional(NORMAL), cor, (corpo.width() - 40.0).min(420.0));
            ui.painter().galley(corpo.center() - g.size() / 2.0, g, cor);
        } else {
            let mut filho = ui.new_child(egui::UiBuilder::new().id_salt(("conversa", t.id)).max_rect(corpo).layout(egui::Layout::top_down(egui::Align::Min)));
            filho.set_clip_rect(corpo);
            egui::ScrollArea::vertical().id_salt(("conversa-rolagem", papo.agente)).auto_shrink(false).stick_to_bottom(true).show(&mut filho, |ui| {
                ui.add_space(6.0);
                let (c, o) = blocos(ui, papo, a.ativo);
                clicado = c;
                opcao = o;
                ui.add_space(6.0);
            });
        }
        if let Some(e) = &self.erro_envio {
            ui.painter().text(pos2(caixa.left() + 4.0, caixa.top() - 6.0), Align2::LEFT_BOTTOM, format!("Não consegui mandar: {e}"), FontId::proportional(PEQUENA), p.erro);
        }
        if let Some(i) = clicado
            && let Some(papo) = self.papo.as_mut()
            && !papo.abertos.remove(&i)
        {
            papo.abertos.insert(i);
        }
        if let Some(n) = opcao {
            self.escolher_opcao(ui.ctx(), a.id, n);
        }
        saida.caixa = Some(Caixa { rect: caixa, tarefa: t.id, foco: a.id });
    }

    /// O topo da conversa: o título da tarefa, o projeto, a branch e o
    /// agente com o estado; à direita, começar outra conversa, ligar o agente
    /// parado e abrir a tarefa.
    #[allow(clippy::too_many_arguments)]
    fn cabeca(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        t: &Tarefa,
        agente: Option<&AgenteTela>,
        rotulos: Option<&HashMap<i64, String>>,
        pode_mudar: bool,
        saida: &mut Saida,
    ) {
        let p = cores();
        let pintor = ui.painter().clone();
        let pintor = &pintor;
        let faixa = Rect::from_min_size(pos2(rect.left() + MARGEM, rect.top()), vec2(rect.width() - 2.0 * MARGEM, ALTURA_CABECA));
        // Os botões à direita, centrados nas duas linhas do cabeçalho
        // (medidos antes, para o título não passar por baixo).
        let bloco = Rect::from_min_size(faixa.min, vec2(faixa.width(), ALTURA_CABECA - 6.0));
        let mut direita = ui.new_child(egui::UiBuilder::new().id_salt(("cabeca-conversa", t.id)).max_rect(bloco).layout(egui::Layout::right_to_left(egui::Align::Center)));
        direita.spacing_mut().item_spacing.x = 8.0;
        if pode_mudar {
            let rotulo = if agente.is_some() { "Nova conversa" } else { "Começar uma conversa" };
            let r = tema::botao_secundario(&mut direita, rotulo).on_hover_text("Abre outro agente nesta tarefa, numa conversa nova ou numa guardada do Claude Code");
            if r.clicked() {
                saida.acoes.push(Acao::NovoAgente { tarefa: t.id, retomar: false });
            }
            if let Some(a) = agente.filter(|a| !a.ativo) {
                let r = tema::botao_secundario(&mut direita, "Retomar conversa").on_hover_text("Liga o agente de novo, na conversa em que parou");
                if r.clicked() {
                    saida.acoes.push(Acao::Iniciar(a.id));
                }
            }
        }
        if tema::botao_secundario(&mut direita, "Abrir a tarefa").on_hover_text("O painel da tarefa: terminal, arquivos, lousa e o resto").clicked() {
            saida.acoes.push(Acao::AbrirTarefa(t.id));
        }
        let largura_botoes = faixa.right() - direita.min_rect().left() + 12.0;
        let x = faixa.left();
        let largura_texto = faixa.width() - largura_botoes;
        texto_cortado(pintor, pos2(x, faixa.top() + 22.0), &t.titulo, forte(15.0), p.texto, largura_texto);
        // A segunda linha: etiqueta do projeto, a branch e o agente.
        let y = faixa.top() + 38.0;
        let mut xi = x;
        if let Some(nome) = rotulos.and_then(|r| r.get(&t.projeto_id)) {
            let e = tema::etiqueta(pintor, pos2(xi, y), nome, tema::fonte_etiqueta(), p.suave);
            xi = e.right() + 8.0;
        }
        if !t.branch.is_empty() {
            let g = pintor.layout_no_wrap(t.branch.clone(), FontId::new(11.5, FontFamily::Monospace), p.suave);
            pintor.galley(pos2(xi, y + 9.5 - g.size().y / 2.0), g.clone(), p.suave);
            xi += g.size().x + 10.0;
        }
        match agente {
            Some(a) => {
                let visual = a.visual();
                tema::ponto(pintor, pos2(xi + 5.0, y + 9.5), 4.0, visual);
                let (estado, hora) = a.estado_curto();
                let texto = format!("{} · {}{}", a.nome_com_papel(), estado.to_lowercase(), hora);
                texto_cortado(pintor, pos2(xi + 14.0, y + 9.5), &texto, FontId::proportional(PEQUENA), visual.cor(), (faixa.right() - xi - 14.0).max(40.0));
            }
            None => {
                pintor.text(pos2(xi, y + 9.5), Align2::LEFT_CENTER, "sem agente", FontId::proportional(PEQUENA), p.suave);
            }
        }
        pintor.hline(faixa.x_range(), rect.top() + ALTURA_CABECA - 6.0, Stroke::new(1.0, p.borda.gamma_multiply(0.7)));
    }

    /// Nenhuma tarefa escolhida: o convite, no meio do painel.
    fn sem_escolha(&mut self, ui: &mut egui::Ui, rect: Rect, ha_tarefas: bool, com_lista: bool, pode_mudar: bool, saida: &mut Saida) {
        let p = cores();
        let texto = match (ha_tarefas, com_lista) {
            (false, _) => "Ainda não há tarefas por aqui.",
            (true, true) => "Escolha uma tarefa na lista para ver a conversa com o agente dela.",
            (true, false) => "Escolha uma conversa na barra lateral para ver o que o agente escreveu.",
        };
        let centro = Rect::from_center_size(rect.center(), vec2((rect.width() - 80.0).min(380.0), 110.0));
        let mut filho = ui.new_child(egui::UiBuilder::new().id_salt("conversas-vazio").max_rect(centro).layout(egui::Layout::top_down(egui::Align::Center)));
        filho.label(egui::RichText::new("Conversas").size(15.0).strong().color(p.texto));
        filho.add_space(6.0);
        filho.add(egui::Label::new(egui::RichText::new(texto).size(12.5).color(p.suave)).wrap());
        filho.add_space(14.0);
        if pode_mudar && tema::botao_principal(&mut filho, "+ Nova tarefa", true).clicked() {
            saida.acoes.push(Acao::NovaTarefa);
        }
    }

    /// A tarefa escolhida não tem agente: o convite a começar.
    fn sem_agente(&mut self, ui: &mut egui::Ui, rect: Rect, t: &Tarefa, pode_mudar: bool, saida: &mut Saida) {
        let p = cores();
        let corpo = Rect::from_min_max(pos2(rect.left(), rect.top() + ALTURA_CABECA), rect.max);
        let centro = Rect::from_center_size(corpo.center(), vec2((corpo.width() - 80.0).min(400.0), 140.0));
        let mut filho = ui.new_child(egui::UiBuilder::new().id_salt(("sem-agente", t.id)).max_rect(centro).layout(egui::Layout::top_down(egui::Align::Center)));
        filho.label(egui::RichText::new("Esta tarefa ainda não tem agente").size(15.0).strong().color(p.texto));
        filho.add_space(6.0);
        filho.add(egui::Label::new(egui::RichText::new("Comece uma conversa: o agente abre na pasta da tarefa e o que ele escreve aparece aqui.").size(12.5).color(p.suave)).wrap());
        filho.add_space(14.0);
        if pode_mudar {
            filho.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if tema::botao_principal(ui, "Começar uma conversa", true).clicked() {
                    saida.acoes.push(Acao::NovoAgente { tarefa: t.id, retomar: false });
                }
                if tema::link_em_linha(ui, "Retomar uma guardada").on_hover_text("Continua uma conversa do Claude Code guardada nesta pasta").clicked() {
                    saida.acoes.push(Acao::NovoAgente { tarefa: t.id, retomar: true });
                }
            });
        }
    }
}

/// Uma tarefa na lista: a marca da coluna, o título e, embaixo, o projeto e
/// o agente com o estado (em âmbar quando espera você); a hora à direita.
fn linha_da_tarefa(pintor: &egui::Painter, rect: Rect, t: &Tarefa, rotulos: Option<&HashMap<i64, String>>) {
    let p = cores();
    let concluida = t.coluna == Coluna::Concluido;
    let (cor, _, marca) = tema::estado_da_tarefa(t.coluna.chave(), t.erro.is_some(), false);
    tema::marca(pintor, pos2(rect.left() + 16.0, rect.top() + 19.0), 4.5, cor, marca);
    let cor_titulo = if concluida { p.suave } else { p.texto };
    let agente = agente_da(t);
    let (estado, hora) = match agente {
        Some(a) => a.estado_curto(),
        None => (String::new(), String::new()),
    };
    let hora = hora.trim_start_matches([' ', '·']).trim().to_string();
    let g_hora = pintor.layout_no_wrap(hora, FontId::proportional(MIUDA), p.suave);
    let largura_hora = if g_hora.size().x > 0.0 { g_hora.size().x + 8.0 } else { 0.0 };
    let x = rect.left() + 30.0;
    let largura = rect.right() - 10.0 - x;
    texto_cortado(pintor, pos2(x, rect.top() + 19.0), &t.titulo, forte(13.0), cor_titulo, largura - largura_hora);
    let mut partes: Vec<String> = Vec::new();
    if let Some(nome) = rotulos.and_then(|r| r.get(&t.projeto_id)) {
        partes.push(nome.clone());
    }
    match agente {
        Some(a) => partes.push(format!("{} · {}", a.nome(), estado.to_lowercase())),
        None => partes.push("sem agente".to_string()),
    }
    let espera = t.motivo.is_some() && !concluida;
    let cor_sub = if espera { p.alerta } else { p.suave };
    texto_cortado(pintor, pos2(x, rect.top() + 38.0), &partes.join(" · "), FontId::proportional(11.5), cor_sub, largura - largura_hora);
    if largura_hora > 0.0 {
        pintor.galley(pos2(rect.right() - 10.0 - g_hora.size().x, rect.top() + 38.0 - g_hora.size().y / 2.0), g_hora, p.suave);
    }
}

/// A altura de uma conversa na lista do painel da barra lateral.
pub const LINHA_PAINEL: f32 = 46.0;

/// As conversas do workspace no painel da barra lateral: as tarefas que
/// têm agente, nos mesmos grupos da aba (quem espera você primeiro), em
/// linhas de título e agente. Com mais de seis, um campo de busca em cima.
/// Devolve a tarefa clicada.
pub fn lista_no_painel(
    ui: &mut egui::Ui,
    tarefas: &[Tarefa],
    projetos: &HashSet<i64>,
    escolhida: Option<i64>,
    busca: &mut String,
    rotulos: Option<&HashMap<i64, String>>,
) -> Option<i64> {
    let p = cores();
    let com_agente: Vec<usize> = tarefas.iter().enumerate().filter(|(_, t)| projetos.contains(&t.projeto_id) && !t.agentes.is_empty()).map(|(i, _)| i).collect();
    if com_agente.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        ui.painter().text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Nenhuma conversa ainda.", FontId::proportional(12.0), p.suave);
        return None;
    }
    if com_agente.len() > 6 {
        let largura = ui.available_width() - 8.0;
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let campo = ui.add(
                egui::TextEdit::singleline(busca)
                    .id(Id::new("painel-busca-conversa"))
                    .hint_text("Buscar conversa")
                    .desired_width(largura)
                    .margin(egui::Margin::symmetric(10, 5)),
            );
            if campo.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                busca.clear();
            }
        });
        ui.add_space(4.0);
    } else {
        busca.clear();
    }
    let termo = busca.trim().to_lowercase();
    let mut indices: Vec<usize> = com_agente.into_iter().filter(|&i| termo.is_empty() || tarefas[i].titulo.to_lowercase().contains(&termo)).collect();
    indices.sort_by_key(|&i| (grupo_da(&tarefas[i]), std::cmp::Reverse(tarefas[i].id)));
    if indices.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        ui.painter().text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Nenhuma conversa com esse nome.", FontId::proportional(12.0), p.suave);
        return None;
    }
    let mut escolher = None;
    let mut grupo_atual = None;
    let largura = ui.available_width();
    for i in indices {
        let t = &tarefas[i];
        let g = grupo_da(t);
        // Os grupos se separam por um respiro (a seção já tem o título;
        // o estado está na linha de cada conversa).
        if grupo_atual.is_some_and(|atual| atual != g) {
            ui.add_space(8.0);
        }
        grupo_atual = Some(g);
        let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA_PAINEL), Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if escolhida == Some(t.id) {
            ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), tema::fundo_escolhido());
        } else if r.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), p.realce);
        }
        linha_compacta(ui.painter(), rect, t, rotulos);
        if r.on_hover_text(&t.titulo).clicked() {
            escolher = Some(t.id);
        }
    }
    escolher
}

/// Uma conversa no painel: a marca, o título e, embaixo, o agente com o
/// estado (em âmbar quando espera você) e a hora à direita.
fn linha_compacta(pintor: &egui::Painter, rect: Rect, t: &Tarefa, rotulos: Option<&HashMap<i64, String>>) {
    let p = cores();
    let concluida = t.coluna == Coluna::Concluido;
    let (cor, _, marca) = tema::estado_da_tarefa(t.coluna.chave(), t.erro.is_some(), false);
    tema::marca(pintor, pos2(rect.left() + 17.0, rect.top() + 16.0), 4.0, cor, marca);
    let agente = agente_da(t);
    let (estado, hora) = agente.map(|a| a.estado_curto()).unwrap_or_default();
    let hora = hora.trim_start_matches([' ', '·']).trim().to_string();
    let g_hora = pintor.layout_no_wrap(hora, FontId::proportional(10.5), p.suave);
    let largura_hora = if g_hora.size().x > 0.0 { g_hora.size().x + 6.0 } else { 0.0 };
    let x = rect.left() + 30.0;
    let largura = rect.right() - 8.0 - x;
    let espera = t.motivo.is_some() && !concluida;
    let fonte = if espera { forte(12.5) } else { FontId::proportional(12.5) };
    let cor_titulo = if concluida { p.suave } else { p.texto };
    texto_cortado(pintor, pos2(x, rect.top() + 16.0), &t.titulo, fonte, cor_titulo, largura);
    let mut partes: Vec<String> = Vec::new();
    if let Some(nome) = rotulos.and_then(|r| r.get(&t.projeto_id)) {
        partes.push(nome.clone());
    }
    if let Some(a) = agente {
        partes.push(format!("{} · {}", a.nome(), estado.to_lowercase()));
    }
    let cor_sub = if espera { p.alerta } else { p.suave };
    texto_cortado(pintor, pos2(x, rect.top() + 33.0), &partes.join(" · "), FontId::proportional(11.0), cor_sub, largura - largura_hora);
    if largura_hora > 0.0 {
        pintor.galley(pos2(rect.right() - 8.0 - g_hora.size().x, rect.top() + 33.0 - g_hora.size().y / 2.0), g_hora, p.suave);
    }
}

/// A conversa de cima para baixo: o que você mandou num balão à direita, as
/// frases do agente em texto corrido, as ferramentas numa linha discreta que
/// abre no clique, a pergunta numa caixa âmbar com as opções em botões.
/// Devolve o grupo de ferramentas clicado e a opção escolhida.
fn blocos(ui: &mut egui::Ui, papo: &Papo, ativo: bool) -> (Option<usize>, Option<u8>) {
    let p = cores();
    let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
    let fonte = FontId::proportional(NORMAL);
    let mono = FontId::new(PEQUENA, FontFamily::Monospace);
    let mut clicado = None;
    let mut opcao = None;
    let ultimo = papo.blocos.len().saturating_sub(1);
    for (i, bloco) in papo.blocos.iter().enumerate() {
        match bloco {
            Bloco::Seu(t) => {
                let partes = montar_frase(ui.painter(), t, NORMAL, p.texto, largura * 0.72 - 24.0);
                let largo = largura_das_partes(&partes) + 24.0;
                let alto = altura_das_partes(&partes) + 16.0;
                let (rect, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
                let balao = Rect::from_min_size(pos2(rect.right() - largo, rect.top()), vec2(largo, alto));
                ui.painter().rect(
                    balao,
                    CornerRadius::same(tema::RAIO_SUPERFICIE),
                    tema::fundo_tingido(p, p.destaque, tema::claro()),
                    Stroke::new(1.0, p.destaque.gamma_multiply(0.35)),
                    StrokeKind::Inside,
                );
                desenhar_partes(ui.painter(), balao.min + vec2(12.0, 8.0), partes, p.texto);
                ui.add_space(10.0);
            }
            Bloco::Frase(t) => {
                let partes = montar_frase(ui.painter(), t, NORMAL, p.texto, largura - 8.0);
                let alto = altura_das_partes(&partes);
                let (rect, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
                desenhar_partes(ui.painter(), rect.min, partes, p.texto);
                ui.add_space(12.0);
            }
            Bloco::Nota(t) => {
                let g = ui.painter().layout(t.clone(), FontId::proportional(MIUDA), p.suave, largura - 8.0);
                let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y), Sense::hover());
                ui.painter().galley(rect.min, g, p.suave);
                ui.add_space(8.0);
            }
            Bloco::Ferramentas(lista) => {
                let aberto = papo.abertos.contains(&i);
                let tem_detalhe = lista.iter().any(Ferramenta::tem_detalhe);
                let resumo = lista.iter().map(Ferramenta::resumo).collect::<Vec<_>>().join(" · ");
                let mut job = egui::text::LayoutJob::simple_singleline(resumo, FontId::proportional(PEQUENA), p.suave);
                job.wrap = egui::text::TextWrapping::truncate_at_width(largura - 24.0);
                let g = ui.painter().layout_job(job);
                let (faixa, r) = ui.allocate_exact_size(vec2(largura, 20.0), if tem_detalhe { Sense::click() } else { Sense::hover() });
                let c = pos2(faixa.left() + 7.0, faixa.center().y);
                let seta = Stroke::new(1.3, p.suave);
                if !tem_detalhe {
                    ui.painter().circle_filled(c, 2.0, p.suave);
                } else if aberto {
                    ui.painter().line_segment([c + vec2(-3.5, -2.0), c + vec2(0.0, 2.0)], seta);
                    ui.painter().line_segment([c + vec2(0.0, 2.0), c + vec2(3.5, -2.0)], seta);
                } else {
                    ui.painter().line_segment([c + vec2(-2.0, -3.5), c + vec2(2.0, 0.0)], seta);
                    ui.painter().line_segment([c + vec2(2.0, 0.0), c + vec2(-2.0, 3.5)], seta);
                }
                ui.painter().galley(pos2(faixa.left() + 20.0, faixa.center().y - g.size().y / 2.0), g, p.suave);
                if tem_detalhe {
                    let dica = if aberto { "Esconder o que cada ferramenta fez" } else { "Ver o que cada ferramenta fez" };
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(dica).clicked() {
                        clicado = Some(i);
                    }
                }
                if aberto {
                    for f in lista {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(&f.resumo(), 0.0, egui::TextFormat::simple(FontId::proportional(PEQUENA), p.suave));
                        if let Some((mais, menos)) = f.contagem() {
                            job.append(&format!("  +{mais}"), 0.0, egui::TextFormat::simple(FontId::proportional(PEQUENA), p.ok));
                            job.append(&format!(" −{menos}"), 0.0, egui::TextFormat::simple(FontId::proportional(PEQUENA), p.erro));
                        }
                        job.wrap.max_width = largura - 24.0;
                        job.wrap.max_rows = 1;
                        let g = ui.painter().layout_job(job);
                        let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y + 3.0), Sense::hover());
                        ui.painter().galley(pos2(rect.left() + 20.0, rect.top()), g, p.suave);
                        for linha in f.resultado.iter().take(3) {
                            let g = ui.painter().layout(linha.clone(), mono.clone(), p.suave, largura - 36.0);
                            let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y + 2.0), Sense::hover());
                            ui.painter().galley(pos2(rect.left() + 32.0, rect.top()), g, p.suave.gamma_multiply(0.8));
                        }
                    }
                }
                ui.add_space(8.0);
            }
            Bloco::Pergunta(q) => {
                if q.opcoes.is_empty() && q.titulo.is_empty() && q.comando.is_empty() && q.texto.is_empty() {
                    continue;
                }
                let largura_texto = (largura - 12.0).min(560.0) - 24.0;
                let rotulo = if q.aprovacao() { "PEDE APROVAÇÃO" } else { "PERGUNTA" };
                let mut partes: Vec<(std::sync::Arc<egui::Galley>, f32)> = Vec::new();
                partes.push((ui.painter().layout(rotulo.to_string(), forte(10.5), p.alerta, largura_texto), 5.0));
                if !q.titulo.is_empty() {
                    partes.push((ui.painter().layout(q.titulo.clone(), forte(NORMAL), p.texto, largura_texto), 3.0));
                }
                for c in &q.comando {
                    partes.push((ui.painter().layout(c.clone(), mono.clone(), p.texto, largura_texto), 2.0));
                }
                for t in &q.texto {
                    partes.push((ui.painter().layout(t.clone(), fonte.clone(), p.suave, largura_texto), 2.0));
                }
                // As opções viram botões só na última pergunta, com o agente rodando.
                let com_botoes = i == ultimo && ativo && papo.rodando && !q.opcoes.is_empty();
                let altura_texto: f32 = partes.iter().map(|(g, v)| g.size().y + v).sum::<f32>() + 16.0;
                let altura = altura_texto + if com_botoes { 42.0 } else { 0.0 };
                // Os botões, lado a lado, também cabem na caixa (a largura do
                // `botao_secundario`: o texto e 28 de folga, 8 entre eles).
                let largura_botoes: f32 = if com_botoes {
                    q.opcoes.iter().map(|(n, t)| ui.painter().layout_no_wrap(format!("{n} · {t}"), FontId::proportional(13.0), p.texto).size().x + 28.0 + 8.0).sum::<f32>() + 16.0
                } else {
                    0.0
                };
                let largura_caixa = (partes.iter().map(|(g, _)| g.size().x).fold(0.0, f32::max) + 24.0).max(largura_botoes).min(largura - 12.0);
                let (rect, _) = ui.allocate_exact_size(vec2(largura, altura), Sense::hover());
                let caixa = Rect::from_min_size(rect.min, vec2(largura_caixa, altura));
                ui.painter().rect(caixa, CornerRadius::same(tema::RAIO_SUPERFICIE), p.alerta.gamma_multiply(0.08), Stroke::new(1.0, p.alerta.gamma_multiply(0.8)), StrokeKind::Inside);
                let mut y = caixa.top() + 10.0;
                for (g, v) in partes {
                    let cor = g.job.sections.first().map(|s| s.format.color).unwrap_or(p.texto);
                    let h = g.size().y;
                    ui.painter().galley(pos2(caixa.left() + 12.0, y), g, cor);
                    y += h + v;
                }
                if com_botoes {
                    let lugar = Rect::from_min_max(pos2(caixa.left() + 12.0, caixa.top() + altura_texto), pos2(caixa.right() - 12.0, caixa.bottom() - 8.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(lugar).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (n, texto) in &q.opcoes {
                            let rotulo = format!("{n} · {texto}");
                            if tema::botao_secundario(ui, &rotulo).clicked() {
                                opcao = Some(*n);
                            }
                        }
                    });
                }
                ui.add_space(12.0);
            }
        }
    }
    (clicado, opcao)
}

/// O fundo de cada painel: um painel suave dentro do cartão (o mesmo da aba Arquivos).
fn painel(ui: &egui::Ui, r: Rect) {
    let p = cores();
    ui.painter().rect(r, CornerRadius::same(tema::RAIO_SUPERFICIE), p.superficie, Stroke::new(1.0, p.borda.gamma_multiply(0.7)), StrokeKind::Inside);
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::dados::EstadoAgente;

    fn tarefa(id: i64, coluna: Coluna, agente: Option<(bool, EstadoAgente)>) -> Tarefa {
        let agentes = agente
            .map(|(ativo, estado)| AgenteTela {
                id: id * 10,
                ferramenta: "claude".into(),
                papel: "dev".into(),
                ativo,
                estado,
                motivo: String::new(),
                desde: "14:32".into(),
                desde_em: String::new(),
                fim: None,
                erro_visto: false,
            })
            .into_iter()
            .collect();
        let mut t = Tarefa {
            id,
            projeto_id: 1,
            projeto: "loja".into(),
            titulo: format!("Tarefa {id}"),
            coluna,
            coluna_auto: false,
            concluida_dia: String::new(),
            branch: String::new(),
            pasta: String::new(),
            em_copia: false,
            agentes,
            motivo: None,
            motivo_desde: String::new(),
            motivo_acao: String::new(),
            erro: None,
            erro_visto: false,
        };
        t.derivar();
        t
    }

    #[test]
    fn grupos_seguem_o_estado_da_tarefa() {
        assert_eq!(grupo_da(&tarefa(1, Coluna::Concluido, None)), Grupo::Concluida);
        assert_eq!(grupo_da(&tarefa(2, Coluna::Trabalhando, Some((true, EstadoAgente::Aguardando)))), Grupo::EsperaVoce);
        assert_eq!(grupo_da(&tarefa(3, Coluna::Trabalhando, Some((true, EstadoAgente::Trabalhando)))), Grupo::ComAgente);
        assert_eq!(grupo_da(&tarefa(4, Coluna::Backlog, Some((false, EstadoAgente::Ocioso)))), Grupo::Parada);
        assert_eq!(grupo_da(&tarefa(5, Coluna::AguardandoVoce, None)), Grupo::EsperaVoce);
    }

    #[test]
    fn o_agente_da_conversa_e_o_que_roda() {
        let mut t = tarefa(1, Coluna::Trabalhando, Some((false, EstadoAgente::Ocioso)));
        t.agentes.push(AgenteTela { id: 99, ativo: true, ..t.agentes[0].clone() });
        assert_eq!(agente_da(&t).map(|a| a.id), Some(99));
    }
}
