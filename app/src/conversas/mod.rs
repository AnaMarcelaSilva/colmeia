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
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::api;
use crate::dados::{AgenteTela, Coluna, Tarefa};
use crate::registro::{self, em_segundo_plano, texto_cortado};
use crate::tema::{self, cores, forte};

mod frase;
use frase::{altura_das_partes, largura_das_partes, montar_frase, mostrar_partes, texto_selecionavel};

/// Quantas linhas do terminal viram a conversa: o histórico inteiro que o
/// núcleo guarda (400 linhas de rolagem e a tela).
const LINHAS: usize = 600;
/// De quanto em quanto tempo a conversa é pedida, com o agente rodando.
const PASSO: f64 = 1.0;
const LARGURA_LISTA: f32 = 360.0;
/// A conversa é uma coluna de leitura no meio do painel: mais larga que
/// isso, a linha fica longa demais para ler.
const LARGURA_CONVERSA: f32 = 900.0;
const VAO: f32 = 12.0;
const LINHA_TAREFA: f32 = 56.0;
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
    /// Uma conversa solta: um agente num projeto, sem tarefa no quadro.
    NovaConversa,
    /// A conversa solta vira tarefa do quadro.
    VirarTarefa(i64),
    /// Abrir o diálogo de agente na tarefa; `retomar` já escolhe a última
    /// conversa guardada do Claude Code.
    NovoAgente {
        tarefa: i64,
        retomar: bool,
    },
    /// Ligar de novo um agente parado.
    Iniciar(i64),
    /// Parar o agente que roda (ele fica na conversa, parado).
    Parar(i64),
    /// Apagar a conversa (ou a tarefa): pede confirmação.
    Apagar(i64),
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
    /// As mensagens da sessão do Claude Code (vazia sem o arquivo).
    sessao: Vec<api::MensagemSessao>,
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
    /// O terminal e, se houver, a conversa guardada pelo Claude Code.
    Texto(i64, Result<api::TextoAgente, String>, Option<api::ConversaSessao>),
    Entrada(Result<(), String>),
}

pub struct Conversas {
    pub escolhida: Option<i64>,
    busca: String,
    /// Os grupos recolhidos na lista (as concluídas começam recolhidas).
    recolhidos: HashSet<Grupo>,
    papo: Option<Papo>,
    /// Um envio está a caminho do núcleo.
    enviando: bool,
    erro_envio: Option<String>,
    /// A tarefa escolhida acabou de mudar: a lista rola até ela uma vez.
    rolar_ate: Option<i64>,
    /// "Ir para o fim" foi clicado: a conversa rola até este ponto no próximo quadro.
    ir_ao_fim: Option<f32>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

impl Default for Conversas {
    fn default() -> Self {
        Conversas {
            escolhida: None,
            busca: String::new(),
            recolhidos: [Grupo::Concluida].into_iter().collect(),
            papo: None,
            enviando: false,
            erro_envio: None,
            rolar_ate: None,
            ir_ao_fim: None,
            canal: mpsc::channel(),
        }
    }
}

/// Em que grupo da lista a tarefa entra, na ordem em que os grupos aparecem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// Quantas mensagens da sessão a conversa mostra.
const MENSAGENS: usize = 400;

/// Os blocos da conversa. Com a sessão do Claude Code, as mensagens vêm
/// dela (inteiras: o terminal só tem a tela de agora, e com a tela cheia do
/// Claude Code nem a rolagem); do terminal fica só o que é de agora, a
/// pergunta aberta e o andamento ("Trabalhando… 44s"). Sem a sessão, tudo
/// vem do terminal.
fn juntar(sessao: &[api::MensagemSessao], linhas: &[String]) -> Vec<Bloco> {
    let da_tela = conversa::interpretar(linhas);
    if sessao.is_empty() {
        return da_tela;
    }
    let mut blocos =
        conversa::blocos_da_sessao(sessao.iter().map(|m| conversa::MensagemSessao { tipo: &m.tipo, texto: &m.texto, nome: &m.nome, argumento: &m.argumento }));
    let de_agora = da_tela.iter().rev().take_while(|b| matches!(b, Bloco::Pergunta(_) | Bloco::Nota(_))).count();
    blocos.extend(da_tela[da_tela.len() - de_agora..].iter().cloned());
    blocos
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
            papo: Some(Papo {
                agente,
                linhas,
                sessao: Vec::new(),
                blocos,
                abertos: HashSet::new(),
                rodando,
                pedindo: false,
                ultimo_pedido: f64::MAX,
                lido: true,
                erro: None,
            }),
            ..Conversas::default()
        }
    }

    /// A tela com a conversa vinda da sessão do Claude Code (e a tela de
    /// agora do terminal), para as fotos.
    #[cfg(test)]
    pub fn de_teste_com_sessao(escolhida: i64, agente: i64, sessao: Vec<api::MensagemSessao>, linhas: Vec<String>) -> Conversas {
        let blocos = juntar(&sessao, &linhas);
        Conversas {
            escolhida: Some(escolhida),
            papo: Some(Papo {
                agente,
                linhas,
                sessao,
                blocos,
                abertos: HashSet::new(),
                rodando: true,
                pedindo: false,
                ultimo_pedido: f64::MAX,
                lido: true,
                erro: None,
            }),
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
                Resposta::Texto(agente, r, sessao) => {
                    let Some(p) = self.papo.as_mut().filter(|p| p.agente == agente) else { continue };
                    p.pedindo = false;
                    p.lido = true;
                    match r {
                        Ok(t) => {
                            let sessao = sessao.filter(|s| s.sessao && !s.mensagens.is_empty()).map(|s| s.mensagens).unwrap_or_default();
                            if p.linhas != t.linhas || p.sessao != sessao {
                                p.blocos = juntar(&sessao, &t.linhas);
                                p.linhas = t.linhas;
                                p.sessao = sessao;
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
                sessao: Vec::new(),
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
            em_segundo_plano(&self.canal.0, ctx, move || {
                let texto = api::texto_do_agente(agente, LINHAS);
                Resposta::Texto(agente, texto, api::conversa_do_agente(agente, MENSAGENS).ok())
            });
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
        // A lista das conversas fica aqui; sem ela (`com_lista` falso), a
        // conversa toma o painel inteiro.
        let direita = if com_lista {
            let lista = Rect::from_min_size(area.min, vec2(LARGURA_LISTA.min(area.width() * 0.36), area.height()));
            painel(ui, lista);
            self.lista(ui, lista, tarefas, no_escopo, rotulos, pode_mudar, &mut saida);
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
                self.sem_escolha(ui, direita, tarefas, no_escopo, rotulos, com_lista, pode_mudar, &mut saida);
            }
        }
        saida
    }

    // A lista

    #[allow(clippy::too_many_arguments)]
    fn lista(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        tarefas: &[Tarefa],
        no_escopo: &HashSet<i64>,
        rotulos: Option<&HashMap<i64, String>>,
        pode_mudar: bool,
        saida: &mut Saida,
    ) {
        let p = cores();
        let mut nova_conversa = false;
        let mut acoes: Vec<Acao> = Vec::new();
        let mut ui = ui
            .new_child(egui::UiBuilder::new().id_salt("conversas-lista").max_rect(rect.shrink(MARGEM_LISTA)).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.set_clip_rect(rect.shrink(2.0));
        // Em cima, "Nova conversa" e a busca.
        if pode_mudar {
            ui.horizontal(|ui| {
                if tema::botao_principal(ui, "+ Nova conversa", true).on_hover_text("Uma conversa com o agente, sem tarefa no quadro").clicked() {
                    nova_conversa = true;
                }
            });
            ui.add_space(8.0);
        }
        let campo = ui.add(
            egui::TextEdit::singleline(&mut self.busca)
                .id(Id::new("conversas-busca"))
                .hint_text("Buscar conversa ou tarefa")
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
        let mut quantos: HashMap<Grupo, usize> = HashMap::new();
        for i in indices {
            let g = grupo_da(&tarefas[i]);
            *quantos.entry(g).or_default() += 1;
            if grupo_atual != Some(g) {
                fileiras.push(Fileira::Grupo(g));
                grupo_atual = Some(g);
            }
            // Num grupo recolhido só o título fica.
            if !self.recolhidos.contains(&g) {
                fileiras.push(Fileira::Tarefa(i));
            }
        }
        if fileiras.is_empty() {
            let texto = if termo.is_empty() { "Nenhuma tarefa por aqui ainda." } else { "Nenhuma tarefa com esse nome." };
            ui.label(egui::RichText::new(texto).size(12.5).color(p.suave));
            return;
        }
        let mut escolher = None;
        let mut alternar = None;
        let rolar_ate = self.rolar_ate.take();
        egui::ScrollArea::vertical().id_salt("conversas-rolagem").auto_shrink(false).show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
            for f in &fileiras {
                match *f {
                    Fileira::Grupo(g) => {
                        // O título do grupo recolhe e abre no clique: a seta e a contagem.
                        let (rect, r) = ui.allocate_exact_size(vec2(largura, 28.0), Sense::click());
                        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let recolhido = self.recolhidos.contains(&g);
                        let cor = if r.hovered() { p.texto } else { p.suave };
                        let c = pos2(rect.left() + 8.0, rect.bottom() - 12.0);
                        let pontos = if recolhido {
                            vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
                        } else {
                            vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
                        };
                        ui.painter().add(egui::Shape::convex_polygon(pontos, cor, Stroke::NONE));
                        let titulo = format!("{} · {}", g.titulo().to_uppercase(), quantos.get(&g).copied().unwrap_or(0));
                        ui.painter().text(pos2(rect.left() + 18.0, rect.bottom() - 8.0), Align2::LEFT_BOTTOM, titulo, tema::fonte_secao(), cor);
                        if r.clicked() {
                            alternar = Some(g);
                        }
                    }
                    Fileira::Tarefa(i) => {
                        let t = &tarefas[i];
                        let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA_TAREFA), Sense::click());
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("conversa {}", t.titulo)));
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
                        // O clique direito: parar ou apagar sem abrir a conversa.
                        if pode_mudar {
                            r.context_menu(|ui| {
                                ui.set_min_width(180.0);
                                if let Some(a) = t.agentes.iter().find(|a| a.ativo)
                                    && ui.button("Parar o agente").clicked()
                                {
                                    acoes.push(Acao::Parar(a.id));
                                    ui.close();
                                }
                                let rotulo = if t.conversa { "Apagar conversa…" } else { "Remover tarefa…" };
                                if ui.button(egui::RichText::new(rotulo).color(cores().erro)).clicked() {
                                    acoes.push(Acao::Apagar(t.id));
                                    ui.close();
                                }
                            });
                        }
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            escolher = Some(t.id);
                        }
                    }
                }
            }
        });
        if let Some(g) = alternar
            && !self.recolhidos.remove(&g)
        {
            self.recolhidos.insert(g);
        }
        saida.acoes.append(&mut acoes);
        if let Some(id) = escolher {
            self.escolhida = Some(id);
            self.erro_envio = None;
        }
        if nova_conversa {
            saida.acoes.push(Acao::NovaConversa);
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
            let mut rolagem = egui::ScrollArea::vertical()
                .id_salt(("conversa-rolagem", papo.agente))
                .auto_shrink(false)
                .stick_to_bottom(true)
                .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL | egui::scroll_area::ScrollSource::SCROLL_BAR);
            if let Some(y) = self.ir_ao_fim.take() {
                rolagem = rolagem.vertical_scroll_offset(y);
            }
            let saida_rolagem = rolagem.show(&mut filho, |ui| {
                ui.add_space(6.0);
                let (c, o) = blocos(ui, &papo.blocos, &papo.abertos, a.ativo && papo.rodando, &a.nome_com_papel());
                clicado = c;
                opcao = o;
                ui.add_space(6.0);
            });
            // Rolada para cima, a conversa ganha um botão para voltar ao fim.
            let fim = (saida_rolagem.content_size.y - saida_rolagem.inner_rect.height()).max(0.0);
            if fim - saida_rolagem.state.offset.y > 120.0 && ir_para_o_fim(ui, corpo) {
                self.ir_ao_fim = Some(fim);
            }
        }
        if let Some(e) = &self.erro_envio {
            ui.painter().text(
                pos2(caixa.left() + 4.0, caixa.top() - 6.0),
                Align2::LEFT_BOTTOM,
                format!("Não consegui mandar: {e}"),
                FontId::proportional(PEQUENA),
                p.erro,
            );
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
        let mut direita =
            ui.new_child(egui::UiBuilder::new().id_salt(("cabeca-conversa", t.id)).max_rect(bloco).layout(egui::Layout::right_to_left(egui::Align::Center)));
        direita.spacing_mut().item_spacing.x = 8.0;
        if pode_mudar {
            let rotulo = if agente.is_some() { "Novo agente" } else { "Começar uma conversa" };
            let r = tema::botao_secundario(&mut direita, rotulo)
                .on_hover_text("Abre outro agente nesta tarefa, numa conversa nova ou numa guardada do Claude Code");
            if r.clicked() {
                saida.acoes.push(Acao::NovoAgente { tarefa: t.id, retomar: false });
            }
            if let Some(a) = agente.filter(|a| !a.ativo) {
                let r = tema::botao_secundario(&mut direita, "Retomar conversa").on_hover_text("Liga o agente de novo, na conversa em que parou");
                if r.clicked() {
                    saida.acoes.push(Acao::Iniciar(a.id));
                }
            }
            if let Some(a) = agente.filter(|a| a.ativo) {
                let r = tema::botao_secundario(&mut direita, "Parar").on_hover_text("Encerra o agente; a conversa fica na lista e dá para retomar");
                if r.clicked() {
                    saida.acoes.push(Acao::Parar(a.id));
                }
            }
        }
        let rotulo_abrir = if t.conversa { "Abrir no painel" } else { "Abrir a tarefa" };
        if tema::botao_secundario(&mut direita, rotulo_abrir).on_hover_text("O painel: terminal, arquivos, lousa e o resto").clicked() {
            saida.acoes.push(Acao::AbrirTarefa(t.id));
        }
        if t.conversa
            && pode_mudar
            && tema::botao_secundario(&mut direita, "Virar tarefa")
                .on_hover_text("Leva esta conversa para o Backlog do quadro, com o agente e tudo o que ele fez")
                .clicked()
        {
            saida.acoes.push(Acao::VirarTarefa(t.id));
        }
        let largura_botoes = faixa.right() - direita.min_rect().left() + 12.0;
        let x = faixa.left();
        let largura_texto = faixa.width() - largura_botoes;
        texto_cortado(pintor, pos2(x, faixa.top() + 22.0), &t.titulo, forte(15.0), p.texto, largura_texto);
        // A segunda linha: etiqueta do projeto, a branch e o agente.
        let y = faixa.top() + 38.0;
        let mut xi = x;
        if t.conversa {
            xi = chip_do_tipo(pintor, pos2(xi, y), true).right() + 8.0;
        }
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

    /// Nenhuma tarefa escolhida: o que pede você agora, em cartões que abrem
    /// a conversa (as que esperam você e as que têm agente rodando; sem
    /// nenhuma das duas, as mais recentes). Sem tarefa nenhuma, o convite a
    /// começar.
    #[allow(clippy::too_many_arguments)]
    fn sem_escolha(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        tarefas: &[Tarefa],
        no_escopo: &HashSet<i64>,
        rotulos: Option<&HashMap<i64, String>>,
        com_lista: bool,
        pode_mudar: bool,
        saida: &mut Saida,
    ) {
        let p = cores();
        let mut visiveis: Vec<&Tarefa> = tarefas.iter().filter(|t| no_escopo.contains(&t.projeto_id)).collect();
        visiveis.sort_by_key(|t| (grupo_da(t), std::cmp::Reverse(t.id)));
        let conta = |g: Grupo| visiveis.iter().filter(|t| grupo_da(t) == g).count();
        let (esperam, rodando) = (conta(Grupo::EsperaVoce), conta(Grupo::ComAgente));
        if visiveis.is_empty() {
            let centro = Rect::from_center_size(rect.center(), vec2((rect.width() - 80.0).min(420.0), 130.0));
            let mut filho =
                ui.new_child(egui::UiBuilder::new().id_salt("conversas-vazio").max_rect(centro).layout(egui::Layout::top_down(egui::Align::Center)));
            filho.label(egui::RichText::new("Nenhuma conversa ainda").font(forte(17.0)).color(p.texto));
            filho.add_space(6.0);
            filho.add(
                egui::Label::new(
                    egui::RichText::new("Comece uma: ela não precisa de tarefa no quadro, e vira tarefa depois se crescer.").size(13.0).color(p.suave),
                )
                .wrap(),
            );
            filho.add_space(16.0);
            if pode_mudar {
                botoes_de_comecar(&mut filho, saida);
            }
            return;
        }
        let largura = (rect.width() - 2.0 * MARGEM - 32.0).min(720.0);
        let coluna =
            Rect::from_min_max(pos2(rect.center().x - largura / 2.0, rect.top() + 36.0), pos2(rect.center().x + largura / 2.0, rect.bottom() - MARGEM));
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("conversas-visao").max_rect(coluna).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.set_clip_rect(rect.shrink(2.0));
        ui.label(egui::RichText::new("Conversas").font(forte(20.0)).color(p.texto));
        ui.add_space(4.0);
        let resumo = match (esperam, rodando) {
            (0, 0) => "Nada esperando você agora. Escolha uma conversa na lista para continuar.".to_string(),
            (0, r) => format!("Nada esperando você. {} rodando.", if r == 1 { "1 agente".to_string() } else { format!("{r} agentes") }),
            (e, 0) => format!("{} esperando você.", if e == 1 { "1 conversa".to_string() } else { format!("{e} conversas") }),
            (e, r) => format!(
                "{} esperando você e {} rodando.",
                if e == 1 { "1 conversa".to_string() } else { format!("{e} conversas") },
                if r == 1 { "1 agente".to_string() } else { format!("{r} agentes") }
            ),
        };
        ui.label(egui::RichText::new(resumo).size(13.5).color(p.suave));
        // Sem a lista ao lado, os botões de começar ficam aqui (com ela, o
        // "+ Nova conversa" já está no topo da lista).
        if pode_mudar && !com_lista {
            ui.add_space(12.0);
            botoes_de_comecar(&mut ui, saida);
        }
        ui.add_space(22.0);
        let secoes: Vec<(&str, Vec<&Tarefa>)> = if esperam + rodando > 0 {
            [Grupo::EsperaVoce, Grupo::ComAgente]
                .into_iter()
                .map(|g| (g.titulo(), visiveis.iter().copied().filter(|t| grupo_da(t) == g).collect::<Vec<_>>()))
                .filter(|(_, v)| !v.is_empty())
                .collect()
        } else {
            let recentes: Vec<&Tarefa> = visiveis.iter().copied().filter(|t| grupo_da(t) == Grupo::Parada).take(5).collect();
            if recentes.is_empty() { Vec::new() } else { vec![("Paradas mais recentes", recentes)] }
        };
        let mut escolher = None;
        egui::ScrollArea::vertical().id_salt("conversas-visao-rolagem").auto_shrink(false).show(&mut ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
            for (titulo, lista) in &secoes {
                ui.label(egui::RichText::new(format!("{} · {}", titulo.to_uppercase(), lista.len())).font(tema::fonte_secao()).color(p.suave));
                for t in lista {
                    if cartao_da_conversa(ui, largura, t, rotulos) {
                        escolher = Some(t.id);
                    }
                }
                ui.add_space(14.0);
            }
        });
        if let Some(id) = escolher {
            self.escolher(id);
            self.erro_envio = None;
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
        filho.add(
            egui::Label::new(
                egui::RichText::new("Comece uma conversa: o agente abre na pasta da tarefa e o que ele escreve aparece aqui.").size(12.5).color(p.suave),
            )
            .wrap(),
        );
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

/// "+ Nova conversa" e "+ Nova tarefa", lado a lado.
fn botoes_de_comecar(ui: &mut egui::Ui, saida: &mut Saida) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if tema::botao_principal(ui, "+ Nova conversa", true).on_hover_text("Uma conversa com o agente, sem tarefa no quadro").clicked() {
            saida.acoes.push(Acao::NovaConversa);
        }
        if tema::botao_secundario(ui, "+ Nova tarefa").clicked() {
            saida.acoes.push(Acao::NovaTarefa);
        }
    });
}

/// Um cartão da visão geral: a marca, o título, o que o agente quer (em
/// âmbar quando espera você), o projeto e a hora; acende sob o mouse e abre
/// a conversa no clique.
fn cartao_da_conversa(ui: &mut egui::Ui, largura: f32, t: &Tarefa, rotulos: Option<&HashMap<i64, String>>) -> bool {
    let p = cores();
    let (rect, r) = ui.allocate_exact_size(vec2(largura, 64.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("abrir conversa {}", t.titulo)));
    let acesa = r.hovered();
    let pintor = ui.painter();
    let fundo = if acesa { p.realce } else { p.superficie_alta };
    pintor.rect(rect, CornerRadius::same(12), fundo, Stroke::new(1.0, p.borda.gamma_multiply(0.8)), StrokeKind::Inside);
    let espera = grupo_da(t) == Grupo::EsperaVoce;
    if espera {
        // A faixa âmbar à esquerda: o que precisa de você salta primeiro.
        let faixa = Rect::from_min_size(rect.min + vec2(0.0, 12.0), vec2(3.0, rect.height() - 24.0));
        pintor.rect_filled(faixa, CornerRadius::same(2), p.alerta);
    }
    let (cor, _, marca) = tema::estado_da_tarefa(t.coluna.chave(), t.erro.is_some(), false);
    let y1 = rect.top() + 23.0;
    let y2 = rect.top() + 43.0;
    tema::marca(pintor, pos2(rect.left() + 22.0, y1), 5.0, cor, marca);
    let x = rect.left() + 38.0;
    let agente = agente_da(t);
    let (estado, hora) = agente.map(|a| a.estado_curto()).unwrap_or_default();
    let direita = rect.right() - 16.0;
    let fim = if acesa { "Abrir  →".to_string() } else { hora_curta(&hora) };
    let g_fim = pintor.layout_no_wrap(fim, FontId::proportional(PEQUENA), if acesa { p.texto } else { p.suave });
    let largura_fim = g_fim.size().x + 14.0;
    pintor.galley(pos2(direita - g_fim.size().x, rect.center().y - g_fim.size().y / 2.0), g_fim, p.suave);
    texto_cortado(pintor, pos2(x, y1), &t.titulo, forte(14.0), p.texto, direita - x - largura_fim);
    let mut job = egui::text::LayoutJob::default();
    let o_que = match (&t.motivo, agente) {
        (Some(m), _) => m.clone(),
        (None, Some(a)) => format!("{} · {}", a.nome_com_papel(), estado.to_lowercase()),
        (None, None) => "Sem agente".to_string(),
    };
    let cor_o_que = if espera { p.alerta } else { agente.map(|a| a.visual().cor()).unwrap_or(p.suave) };
    job.append(&o_que, 0.0, egui::TextFormat::simple(FontId::proportional(12.5), cor_o_que));
    if let Some(nome) = rotulos.and_then(|r| r.get(&t.projeto_id)) {
        job.append(&format!("  ·  {nome}"), 0.0, egui::TextFormat::simple(FontId::proportional(12.5), p.suave));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width((direita - x - largura_fim).max(20.0));
    let g = pintor.layout_job(job);
    pintor.galley(pos2(x, y2 - g.size().y / 2.0), g, p.suave);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Uma tarefa na lista: a marca da coluna e o título com a hora à direita;
/// embaixo, o estado do agente (em âmbar quando espera você) e o projeto. O
/// chip CONVERSA só nas conversas soltas: tarefa é o normal e não precisa
/// de rótulo.
fn linha_da_tarefa(pintor: &egui::Painter, rect: Rect, t: &Tarefa, rotulos: Option<&HashMap<i64, String>>) {
    let p = cores();
    let concluida = t.coluna == Coluna::Concluido;
    let (cor, _, marca) = tema::estado_da_tarefa(t.coluna.chave(), t.erro.is_some(), false);
    let y1 = rect.top() + 20.0;
    let y2 = rect.top() + 39.0;
    tema::marca(pintor, pos2(rect.left() + 15.0, y1), 4.5, cor, marca);
    let agente = agente_da(t);
    let (estado, hora) = match agente {
        Some(a) => a.estado_curto(),
        None => (String::new(), String::new()),
    };
    let x = rect.left() + 30.0;
    let direita = rect.right() - 10.0;
    let g_hora = pintor.layout_no_wrap(hora_curta(&hora), FontId::proportional(MIUDA), p.suave);
    let largura_hora = if g_hora.size().x > 0.0 { g_hora.size().x + 10.0 } else { 0.0 };
    pintor.galley(pos2(direita - g_hora.size().x, y1 - g_hora.size().y / 2.0), g_hora, p.suave);
    let cor_titulo = if concluida { p.suave } else { p.texto };
    texto_cortado(pintor, pos2(x, y1), &t.titulo, forte(13.0), cor_titulo, direita - x - largura_hora);
    let mut xi = x;
    if t.conversa {
        xi = chip_do_tipo(pintor, pos2(xi, y2 - 8.0), true).right() + 6.0;
    }
    let espera = t.motivo.is_some() && !concluida;
    let (texto_estado, cor_estado) = match agente {
        Some(_) if espera => (estado, p.alerta),
        Some(a) if a.ativo => (estado, a.visual().cor()),
        Some(_) => (estado, p.suave),
        None => ("Sem agente".to_string(), p.suave),
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(&texto_estado, 0.0, egui::TextFormat::simple(FontId::proportional(11.5), cor_estado));
    if let Some(nome) = rotulos.and_then(|r| r.get(&t.projeto_id)) {
        job.append(&format!("  ·  {nome}"), 0.0, egui::TextFormat::simple(FontId::proportional(11.5), p.suave));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width((direita - xi).max(20.0));
    let g = pintor.layout_job(job);
    pintor.galley(pos2(xi, y2 - g.size().y / 2.0), g, p.suave);
}

/// " às 14:57" ou " · 14:32" vira "14:57".
fn hora_curta(hora: &str) -> String {
    hora.trim_start_matches([' ', '·']).trim_start_matches("às").trim().to_string()
}

/// O chip que diz o que é: CONVERSA (solta, fora do quadro) em cinza ou
/// TAREFA em destaque (hoje só a conversa solta leva chip). Desenhado pelo
/// canto de cima à esquerda; devolve o rect.
fn chip_do_tipo(pintor: &egui::Painter, pos: egui::Pos2, conversa: bool) -> Rect {
    let p = cores();
    let (texto, cor) = if conversa { ("CONVERSA", p.suave) } else { ("TAREFA", p.destaque) };
    let g = pintor.layout_no_wrap(texto.into(), forte(9.5), cor);
    let rect = Rect::from_min_size(pos, vec2(g.size().x + 10.0, 16.0));
    pintor.rect_filled(rect, CornerRadius::same(4), cor.gamma_multiply(0.14));
    pintor.galley(pos2(rect.left() + 5.0, rect.center().y - g.size().y / 2.0), g, cor);
    rect
}

/// A conversa de cima para baixo: o que você mandou num balão à direita, as
/// frases do agente em texto corrido, as ferramentas numa linha discreta que
/// abre no clique, a pergunta numa caixa âmbar com as opções em botões.
/// `abertos` são os grupos abertos; com `responde`, a última pergunta ganha
/// os botões. Devolve o grupo de ferramentas clicado e a opção escolhida.
pub fn blocos(ui: &mut egui::Ui, blocos: &[Bloco], abertos: &HashSet<usize>, responde: bool, nome: &str) -> (Option<usize>, Option<u8>) {
    let p = cores();
    // A vez do agente começa com o nome dele, como numa conversa em grupo.
    let mut nova_vez = true;
    let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
    let mono = FontId::new(PEQUENA, FontFamily::Monospace);
    let mut clicado = None;
    let mut opcao = None;
    let ultimo = blocos.len().saturating_sub(1);
    for (i, bloco) in blocos.iter().enumerate() {
        match bloco {
            Bloco::Seu(t) => {
                let partes = montar_frase(ui.painter(), t, NORMAL, p.texto, largura * 0.72 - 24.0);
                let largo = largura_das_partes(&partes) + 24.0;
                let alto_extra = 4.0;
                let alto = altura_das_partes(&partes) + 16.0 + alto_extra;
                let (rect, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
                let balao = Rect::from_min_size(pos2(rect.right() - largo, rect.top()), vec2(largo, alto));
                // Um balão macio, sem moldura, como num app de conversa.
                ui.painter().rect_filled(balao, CornerRadius { nw: 18, ne: 18, sw: 18, se: 6 }, tema::fundo_tingido(p, p.destaque, tema::claro()));
                mostrar_partes(ui, balao.min + vec2(12.0, 8.0 + alto_extra / 2.0), partes, p.texto);
                ui.add_space(18.0);
                nova_vez = true;
            }
            Bloco::Frase(t) => {
                if std::mem::take(&mut nova_vez) {
                    rotulo_da_vez(ui, largura, nome);
                }
                let partes = montar_frase(ui.painter(), t, NORMAL, p.texto, largura - 8.0);
                let alto = altura_das_partes(&partes);
                let (rect, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
                mostrar_partes(ui, rect.min, partes, p.texto);
                ui.add_space(14.0);
            }
            Bloco::Nota(t) => {
                let nota = nota_legivel(t);
                // "Levou 9s · terminou às 14:57" fecha a vez: uma linha no meio, com o texto.
                if nota.starts_with("Levou ") {
                    let g = ui.painter().layout_no_wrap(nota, FontId::proportional(MIUDA), p.suave);
                    let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y + 8.0), Sense::hover());
                    let c = rect.center();
                    let meio = g.size().x / 2.0 + 12.0;
                    let traco = Stroke::new(1.0, p.borda.gamma_multiply(0.7));
                    ui.painter().hline(rect.left()..=(c.x - meio).max(rect.left()), c.y, traco);
                    ui.painter().hline((c.x + meio).min(rect.right())..=rect.right(), c.y, traco);
                    ui.painter().galley(c - g.size() / 2.0, g, p.suave);
                    ui.add_space(16.0);
                    nova_vez = true;
                    continue;
                }
                // O andamento de agora ganha o ponto do agente trabalhando.
                if nota.starts_with("Trabalhando") {
                    let g = ui.painter().layout_no_wrap(nota, FontId::proportional(PEQUENA), p.destaque);
                    let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y + 4.0), Sense::hover());
                    ui.painter().circle_filled(pos2(rect.left() + 4.0, rect.center().y), 3.5, p.destaque);
                    ui.painter().galley(pos2(rect.left() + 14.0, rect.center().y - g.size().y / 2.0), g, p.destaque);
                    ui.add_space(10.0);
                    continue;
                }
                let g = ui.painter().layout(nota, FontId::proportional(MIUDA), p.suave, largura - 8.0);
                let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y), Sense::hover());
                texto_selecionavel(ui, Rect::from_min_size(rect.min, g.size()), g);
                ui.add_space(10.0);
            }
            Bloco::Ferramentas(lista) => {
                if std::mem::take(&mut nova_vez) {
                    rotulo_da_vez(ui, largura, nome);
                }
                let aberto = abertos.contains(&i);
                let tem_detalhe = lista.iter().any(Ferramenta::tem_detalhe);
                // Por tipo e contagem ("Leu 2 arquivos e rodou 3 comandos"),
                // com o total das edições; o comando inteiro só aberto.
                let fonte = FontId::proportional(PEQUENA);
                let mut job = egui::text::LayoutJob::default();
                job.append(&conversa::resumo_do_grupo(lista), 0.0, egui::TextFormat::simple(fonte.clone(), p.suave));
                let (mais, menos) = lista.iter().filter_map(Ferramenta::contagem).fold((0, 0), |(a, b), (m, n)| (a + m, b + n));
                if mais + menos > 0 {
                    job.append(&format!("   +{mais}"), 0.0, egui::TextFormat::simple(fonte.clone(), p.ok));
                    job.append(&format!(" −{menos}"), 0.0, egui::TextFormat::simple(fonte, p.erro));
                }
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
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("ferramentas {i}")));
                if tem_detalhe {
                    let dica = if aberto { "Esconder o que cada ferramenta fez" } else { "Ver o que cada ferramenta fez" };
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(dica).clicked() {
                        clicado = Some(i);
                    }
                }
                if aberto {
                    // Cada ferramenta numa linha: o verbo e o argumento inteiro
                    // em monoespaçada (cortado na largura), com um fio à esquerda.
                    let topo = ui.cursor().top();
                    ui.add_space(2.0);
                    for f in lista {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(f.verbo(), 0.0, egui::TextFormat::simple(FontId::proportional(PEQUENA), p.suave));
                        let argumento = f.argumento_em_linha();
                        if !argumento.is_empty() {
                            job.append(&format!("  {argumento}"), 0.0, egui::TextFormat::simple(mono.clone(), p.texto.gamma_multiply(0.85)));
                        }
                        if let Some((mais, menos)) = f.contagem() {
                            job.append(&format!("  +{mais}"), 0.0, egui::TextFormat::simple(FontId::proportional(PEQUENA), p.ok));
                            job.append(&format!(" −{menos}"), 0.0, egui::TextFormat::simple(FontId::proportional(PEQUENA), p.erro));
                        }
                        job.wrap = egui::text::TextWrapping::truncate_at_width(largura - 36.0);
                        let g = ui.painter().layout_job(job);
                        let (rect, r) = ui.allocate_exact_size(vec2(largura, g.size().y + 4.0), Sense::hover());
                        if !argumento.is_empty() {
                            r.on_hover_text(egui::RichText::new(argumento).font(mono.clone()));
                        }
                        ui.painter().galley(pos2(rect.left() + 24.0, rect.top() + 2.0), g, p.suave);
                        for linha in f.resultado.iter().take(3) {
                            let g = ui.painter().layout(linha.clone(), mono.clone(), p.suave, largura - 48.0);
                            let (rect, _) = ui.allocate_exact_size(vec2(largura, g.size().y + 2.0), Sense::hover());
                            ui.painter().galley(pos2(rect.left() + 36.0, rect.top()), g, p.suave.gamma_multiply(0.8));
                        }
                    }
                    let fundo = ui.cursor().top();
                    ui.painter().vline(faixa.left() + 7.0, (topo + 2.0)..=(fundo - 2.0), Stroke::new(1.0, p.borda));
                }
                ui.add_space(8.0);
            }
            Bloco::Pergunta(q) => {
                if q.opcoes.is_empty() && q.titulo.is_empty() && q.comando.is_empty() && q.texto.is_empty() {
                    continue;
                }
                // As opções viram botões só na última pergunta, com o agente rodando.
                let com_botoes = i == ultimo && responde && !q.opcoes.is_empty();
                if let Some(n) = cartao_da_pergunta(ui, q, largura.min(640.0), com_botoes, i) {
                    opcao = Some(n);
                }
                ui.add_space(14.0);
            }
        }
    }
    (clicado, opcao)
}

/// O botão redondo no pé da conversa que volta ao fim dela. Devolve o clique.
fn ir_para_o_fim(ui: &mut egui::Ui, corpo: Rect) -> bool {
    let p = cores();
    let texto = "Ir para o fim";
    let g = ui.painter().layout_no_wrap(texto.into(), FontId::proportional(PEQUENA), p.texto);
    let tamanho = vec2(g.size().x + 44.0, 30.0);
    let rect = Rect::from_center_size(pos2(corpo.center().x, corpo.bottom() - 10.0 - tamanho.y / 2.0), tamanho);
    let r = ui.interact(rect, Id::new("conversa-ir-ao-fim"), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, texto));
    let fundo = if r.hovered() { p.realce } else { p.superficie_alta };
    ui.painter().rect(rect, CornerRadius::same(15), fundo, Stroke::new(1.0, p.borda), StrokeKind::Inside);
    // A seta para baixo, desenhada (não depende da fonte ter o caractere).
    let c = pos2(rect.left() + 18.0, rect.center().y);
    let traco = Stroke::new(1.5, p.texto);
    ui.painter().line_segment([c + vec2(0.0, -5.0), c + vec2(0.0, 5.0)], traco);
    ui.painter().line_segment([c + vec2(-4.0, 1.0), c + vec2(0.0, 5.0)], traco);
    ui.painter().line_segment([c + vec2(4.0, 1.0), c + vec2(0.0, 5.0)], traco);
    ui.painter().galley(pos2(rect.left() + 30.0, rect.center().y - g.size().y / 2.0), g, p.texto);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// O nome do agente no começo da vez dele: um ponto e o nome, pequenos.
fn rotulo_da_vez(ui: &mut egui::Ui, largura: f32, nome: &str) {
    let p = cores();
    let (rect, _) = ui.allocate_exact_size(vec2(largura, 18.0), Sense::hover());
    ui.painter().circle_filled(pos2(rect.left() + 4.0, rect.center().y), 3.5, p.destaque);
    ui.painter().text(pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, nome, forte(11.5), p.suave);
    ui.add_space(4.0);
}

/// O cartão em que o agente pede algo: o rótulo, o título em português, a
/// descrição, o comando num bloco de código e as opções numa lista em que a
/// linha sob o mouse acende (só na pergunta que ainda espera). Devolve a
/// opção clicada.
fn cartao_da_pergunta(ui: &mut egui::Ui, q: &conversa::Pergunta, largura: f32, com_botoes: bool, indice: usize) -> Option<u8> {
    let p = cores();
    let mut escolhida = None;
    let aprovacao = q.aprovacao();
    let rotulo = if aprovacao { "Pede sua aprovação" } else { "Pergunta" };
    let borda = if com_botoes { p.alerta.gamma_multiply(0.55) } else { p.borda };
    egui::Frame::new().fill(p.superficie_alta).stroke(Stroke::new(1.0, borda)).corner_radius(CornerRadius::same(16)).inner_margin(egui::Margin::same(14)).show(
        ui,
        |ui| {
            let largo = largura - 28.0;
            ui.set_width(largo);
            ui.spacing_mut().item_spacing.y = 6.0;
            // O rótulo com o ponto, como o estado do agente no cabeçalho.
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, if com_botoes { p.alerta } else { p.suave });
                ui.label(egui::RichText::new(rotulo).font(FontId::proportional(PEQUENA)).color(if com_botoes { p.alerta } else { p.suave }));
            });
            let titulo = titulo_da_pergunta(&q.titulo);
            if !titulo.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(titulo).font(forte(14.5)).color(p.texto)).selectable(true).wrap());
            }
            let (pergunta, avisos): (Vec<&String>, Vec<&String>) = q.texto.iter().partition(|t| t.ends_with('?'));
            let mut avisos = avisos.into_iter();
            // A primeira linha antes do comando é a descrição do que ele faz.
            if aprovacao
                && !q.comando.is_empty()
                && let Some(d) = avisos.next()
            {
                ui.add(egui::Label::new(egui::RichText::new(d.as_str()).size(NORMAL).color(p.texto)).selectable(true).wrap());
            }
            if !q.comando.is_empty() {
                ui.add_space(2.0);
                egui::Frame::new().fill(p.realce).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width(largo - 24.0);
                    let comando = q.comando.join("\n");
                    ui.add(
                        egui::Label::new(egui::RichText::new(comando).font(FontId::new(PEQUENA, FontFamily::Monospace)).color(p.texto)).selectable(true).wrap(),
                    );
                });
                ui.add_space(2.0);
            }
            for t in avisos {
                ui.add(egui::Label::new(egui::RichText::new(t.as_str()).size(PEQUENA).color(p.suave)).selectable(true).wrap());
            }
            for t in pergunta {
                let t = if t.as_str() == "Do you want to proceed?" { "Posso seguir?" } else { t.as_str() };
                ui.add(egui::Label::new(egui::RichText::new(t).size(NORMAL).color(p.texto)).selectable(true).wrap());
            }
            if q.opcoes.is_empty() {
                return;
            }
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (n, texto) in &q.opcoes {
                let fonte = FontId::proportional(NORMAL);
                let g = ui.painter().layout(texto.clone(), fonte.clone(), p.texto, largo - 72.0);
                let alto = (g.size().y + 16.0).max(36.0);
                let (linha, r) = ui.allocate_exact_size(vec2(largo, alto), if com_botoes { Sense::click() } else { Sense::hover() });
                let acesa = com_botoes && r.hovered();
                if acesa {
                    ui.painter().rect_filled(linha, CornerRadius::same(10), p.realce);
                }
                // O número num quadradinho, como a tecla que o terminal esperaria.
                let tecla = Rect::from_center_size(pos2(linha.left() + 18.0, linha.center().y), vec2(22.0, 22.0));
                ui.painter().rect(tecla, CornerRadius::same(6), Color32::TRANSPARENT, Stroke::new(1.0, p.borda), StrokeKind::Inside);
                ui.painter().text(tecla.center(), Align2::CENTER_CENTER, n.to_string(), FontId::proportional(PEQUENA), p.suave);
                let cor = if com_botoes { p.texto } else { p.suave };
                ui.painter().galley(pos2(linha.left() + 40.0, linha.center().y - g.size().y / 2.0), g, cor);
                if acesa {
                    ui.painter().text(pos2(linha.right() - 14.0, linha.center().y), Align2::RIGHT_CENTER, "→", fonte, p.texto);
                }
                if com_botoes && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    escolhida = Some(*n);
                }
            }
            let _ = indice;
        },
    );
    escolhida
}

/// O título da caixa do Claude Code em português ("Bash command" vira
/// "Rodar um comando"); um título do agente fica como veio.
fn titulo_da_pergunta(titulo: &str) -> String {
    match titulo.trim() {
        "Bash command" => "Rodar um comando",
        "Edit file" | "Update file" => "Editar um arquivo",
        "Create file" | "Write file" => "Criar um arquivo",
        "Read file" => "Ler um arquivo",
        "Fetch" | "Web fetch" => "Abrir uma página",
        "Web search" => "Pesquisar na web",
        outro => return outro.to_string(),
    }
    .to_string()
}

/// A linha de estado do Claude Code em português: "Churned for 8s · done
/// 8:43" vira "Levou 8s · terminou às 8:43"; "Cascading… (44s · ↓ 2.7k
/// tokens)" vira "Trabalhando… 44s". O resto fica como veio.
fn nota_legivel(nota: &str) -> String {
    let partes: Vec<&str> = nota.split(" · ").collect();
    if let Some((verbo, tempo)) = partes[0].split_once(" for ")
        && !verbo.contains(' ')
        && verbo.ends_with("ed")
    {
        let mut saida = format!("Levou {tempo}");
        for p in &partes[1..] {
            match p.strip_prefix("done ") {
                Some(hora) => saida.push_str(&format!(" · terminou às {hora}")),
                None => saida.push_str(&format!(
                    " · {}",
                    p.replace("shells still running", "terminais ainda rodando").replace("shell still running", "terminal ainda rodando")
                )),
            }
        }
        return saida;
    }
    if let Some((verbo, resto)) = nota.split_once("… (")
        && !verbo.contains(' ')
    {
        let tempo = resto.split([' ', ')']).next().unwrap_or("");
        return if tempo.is_empty() { "Trabalhando…".to_string() } else { format!("Trabalhando… {tempo}") };
    }
    nota.to_string()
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
            conversa: false,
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
