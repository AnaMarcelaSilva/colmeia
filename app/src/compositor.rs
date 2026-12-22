//! Caixa de mensagem do painel da tarefa. Enter envia e Shift+Enter ou
//! Ctrl+Enter quebram a linha, como no terminal do Claude Code (a regra fica
//! em `teclas`). Colar texto com várias linhas não envia. Ctrl+V com uma
//! imagem na área de transferência anexa a imagem: ela
//! vai para o núcleo como PNG (a tela não escreve nos dados), fica anexada à
//! tarefa, e o caminho que o núcleo devolve vai junto na mensagem, que é como
//! o Claude Code e o Codex recebem imagens.
//!
//! A seta para cima traz as mensagens já enviadas ao agente em foco, como no
//! terminal. O histórico fica no núcleo (sobrevive a fechar a Colmeia) e é
//! lido uma vez por agente, numa thread; nada é consultado por tempo.
//!
//! Com o ditado ligado no perfil, um microfone ao lado do Enviar abre e
//! fecha o microfone (veja `voz`); o texto transcrito entra no rascunho e
//! nunca é enviado sozinho.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, ColorImage, CornerRadius, Event, Key, Modifiers, TextureHandle, TextureOptions, vec2};

use crate::api;
use crate::dados::AgenteTela;
use crate::teclas;
use crate::tema::{self, cores};
use crate::voz;

/// Os arquivos de imagem escolhidos para a tarefa.
type Escolhidos = (i64, Vec<std::path::PathBuf>);

/// Mensagens guardadas por agente (o núcleo guarda o mesmo tanto).
const MAX_HISTORICO: usize = 200;

/// Navegação pelo histórico de um agente, sem nada de tela (dá para testar).
/// `itens` vai da mais nova para a mais antiga.
#[derive(Default, Debug)]
pub struct Historico {
    itens: Vec<String>,
    posicao: Option<usize>,
    rascunho_guardado: String,
}

impl Historico {
    pub fn novo(itens: Vec<String>) -> Self {
        Historico { itens, ..Default::default() }
    }

    pub fn len(&self) -> usize {
        self.itens.len()
    }

    pub fn navegando(&self) -> bool {
        self.posicao.is_some()
    }

    /// "Mensagem 3 de 41": a posição (contando da mais nova) e o total.
    pub fn onde(&self) -> Option<(usize, usize)> {
        self.posicao.map(|p| (p + 1, self.itens.len()))
    }

    /// Seta para cima: a primeira guarda o rascunho e traz a mais nova; as
    /// outras vão para as mais antigas. Na mais antiga, fica nela (None).
    pub fn subir(&mut self, atual: &str) -> Option<String> {
        let proxima = match self.posicao {
            None if self.itens.is_empty() => return None,
            None => {
                self.rascunho_guardado = atual.to_string();
                0
            }
            Some(p) if p + 1 < self.itens.len() => p + 1,
            Some(_) => return None,
        };
        self.posicao = Some(proxima);
        Some(self.itens[proxima].clone())
    }

    /// Seta para baixo: volta para as mais novas e, depois da mais nova,
    /// devolve o rascunho e encerra a navegação.
    pub fn descer(&mut self) -> Option<String> {
        match self.posicao? {
            0 => self.cancelar(),
            p => {
                self.posicao = Some(p - 1);
                Some(self.itens[p - 1].clone())
            }
        }
    }

    /// Esc: devolve o rascunho e encerra a navegação.
    pub fn cancelar(&mut self) -> Option<String> {
        self.posicao.take()?;
        Some(std::mem::take(&mut self.rascunho_guardado))
    }

    /// O texto foi editado: ele passa a ser o rascunho, sem navegação.
    pub fn editou(&mut self) {
        self.posicao = None;
        self.rascunho_guardado.clear();
    }

    /// Uma mensagem enviada entra na frente (a repetição seguida não entra).
    pub fn acrescentar(&mut self, texto: &str) {
        self.editou();
        if self.itens.first().is_some_and(|t| t == texto) {
            return;
        }
        self.itens.insert(0, texto.to_string());
        self.itens.truncate(MAX_HISTORICO);
    }

    /// Tira a mais nova se for este texto (o núcleo não guardou).
    pub fn desfazer(&mut self, texto: &str) {
        if self.itens.first().is_some_and(|t| t == texto) {
            self.itens.remove(0);
        }
    }
}

/// O que as threads do histórico respondem.
enum RespostaHistorico {
    Lido(i64, Result<Vec<String>, String>),
    /// O núcleo não guardou (parece ter senha ou chave).
    NaoGuardada(i64, String),
}

/// Maior imagem aceita (em pixels), para uma colagem acidental não travar a tela.
const MAIOR_IMAGEM: usize = 40_000_000;
const LADO_MINIATURA: f32 = 52.0;

struct Anexo {
    id: i64,
    caminho: String,
    miniatura: TextureHandle,
}

pub struct Compositor {
    rascunho: String,
    pub para_todos: bool,
    pub focar: bool,
    anexos: Vec<Anexo>,
    aviso: Option<String>,
    /// Quando houve a última colagem de texto, para não tratar o mesmo Ctrl+V como imagem.
    colou_texto_em: f64,
    /// Histórico de cada agente, lido do núcleo na primeira vez que ele fica em foco.
    historicos: HashMap<i64, Historico>,
    lendo: HashSet<i64>,
    respostas: (Sender<RespostaHistorico>, Receiver<RespostaHistorico>),
    /// "Não ficou no histórico…": some na próxima edição, não por tempo.
    aviso_historico: Option<String>,
    /// A caixa tinha o teclado no quadro anterior (o egui solta o foco no
    /// Esc antes de a caixa ver a tecla).
    tinha_foco: bool,
    /// Linhas que o texto ocupou no último quadro, com as quebras automáticas.
    linhas_vistas: usize,
    /// Composição de acento (IME) em andamento: o Enter dela não envia.
    composicao: teclas::Composicao,
    /// O microfone foi clicado neste quadro (quem tem o ditado abre ou fecha).
    pub clicou_microfone: bool,
    /// Os arquivos escolhidos no seletor (que roda fora da tela), com a tarefa.
    escolhidos: (Sender<Escolhidos>, Receiver<Escolhidos>),
}

impl Default for Compositor {
    fn default() -> Self {
        Compositor {
            rascunho: String::new(),
            para_todos: false,
            focar: false,
            anexos: Vec::new(),
            aviso: None,
            colou_texto_em: 0.0,
            historicos: HashMap::new(),
            lendo: HashSet::new(),
            respostas: mpsc::channel(),
            aviso_historico: None,
            tinha_foco: false,
            linhas_vistas: 1,
            composicao: teclas::Composicao::default(),
            clicou_microfone: false,
            escolhidos: mpsc::channel(),
        }
    }
}

/// Altura da linha de dica embaixo da caixa.
pub const ALTURA_DICA: f32 = 24.0;
/// O campo de texto vazio, com a folga de cima.
const ALTURA_CAMPO: f32 = 52.0;
/// A barra de baixo da caixa: anexar, para quem vai, o microfone e o enviar.
const ALTURA_BARRA: f32 = 44.0;
const ID: &str = "compositor";

/// O que enviar e para quem.
pub struct Envio {
    pub destinos: Vec<i64>,
    pub texto: String,
}

impl Compositor {
    /// Altura que a caixa precisa: cresce com o texto até 5 linhas, mais a
    /// fileira de imagens e a linha de dica.
    pub fn altura(&self) -> f32 {
        // As linhas quebradas pela largura contam (o último quadro mediu);
        // passando de 5, o campo rola por dentro.
        let linhas = self.rascunho.split('\n').count().max(self.linhas_vistas).clamp(1, 5) as f32;
        let imagens = if self.anexos.is_empty() { 0.0 } else { LADO_MINIATURA + 10.0 };
        // O campo em cima (uma linha a mais de folga) e a barra de baixo.
        ALTURA_CAMPO + 20.0 * (linhas - 1.0) + ALTURA_BARRA + imagens + ALTURA_DICA
    }

    /// O teclado está na caixa de mensagem.
    /// Põe uma citação (como "@src/main.rs") no fim da mensagem em escrita e
    /// leva o teclado para a caixa.
    pub fn citar(&mut self, texto: &str) {
        if !self.rascunho.is_empty() && !self.rascunho.ends_with([' ', '\n']) {
            self.rascunho.push(' ');
        }
        self.rascunho.push_str(texto);
        self.rascunho.push(' ');
        self.focar = true;
    }

    /// O texto ditado entra no fim do rascunho, para revisar: nada é enviado.
    pub fn ditar(&mut self, texto: &str) {
        if !self.rascunho.is_empty() && !self.rascunho.ends_with([' ', '\n']) {
            self.rascunho.push(' ');
        }
        self.rascunho.push_str(texto.trim());
        self.focar = true;
        self.aviso_historico = None;
    }

    pub fn com_foco(ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(egui::Id::new(ID)))
    }

    /// Quantas mensagens do agente estão guardadas (0 se ainda não foi lido).
    pub fn tamanho_historico(&self, agente: i64) -> usize {
        self.historicos.get(&agente).map_or(0, Historico::len)
    }

    /// O agente saiu (ou o histórico dele foi apagado): esquece o que estava aqui.
    pub fn esquecer(&mut self, agente: i64) {
        self.historicos.remove(&agente);
    }

    /// Histórico apagado no núcleo: fica vazio aqui também, sem ler de novo.
    pub fn historico_limpo(&mut self, agente: i64) {
        self.historicos.insert(agente, Historico::default());
    }

    /// Lê o histórico do agente em foco uma vez, numa thread.
    fn ler_historico(&mut self, ctx: &egui::Context, agente: i64) {
        if agente == 0 || self.historicos.contains_key(&agente) || !self.lendo.insert(agente) {
            return;
        }
        let envio = self.respostas.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let lido = api::mensagens(agente).map(|l| l.into_iter().map(|m| m.texto).collect());
            let _ = envio.send(RespostaHistorico::Lido(agente, lido));
            ctx.request_repaint();
        });
    }

    fn receber_historicos(&mut self) {
        while let Ok(r) = self.respostas.1.try_recv() {
            match r {
                RespostaHistorico::Lido(agente, resultado) => {
                    self.lendo.remove(&agente);
                    match resultado {
                        Ok(itens) => {
                            self.historicos.entry(agente).or_insert_with(|| Historico::novo(itens));
                        }
                        // O histórico é conveniência: um erro fica só no log.
                        Err(e) => eprintln!("histórico de mensagens do agente {agente}: {e}"),
                    }
                }
                RespostaHistorico::NaoGuardada(agente, texto) => {
                    if let Some(h) = self.historicos.get_mut(&agente) {
                        h.desfazer(&texto);
                    }
                    self.aviso_historico = Some("Enviada. Não ficou no histórico porque parece ter uma senha ou chave.".into());
                }
            }
        }
    }

    /// Guarda o texto enviado no histórico de cada destino: aqui na hora, no núcleo numa thread.
    fn guardar_no_historico(&mut self, ctx: &egui::Context, destinos: &[i64], texto: &str) {
        if texto.trim().is_empty() {
            return;
        }
        for &agente in destinos {
            if let Some(h) = self.historicos.get_mut(&agente) {
                h.acrescentar(texto);
            }
            // 0 é "sem agente" (como em ler_historico): nada a guardar no núcleo.
            if agente == 0 {
                continue;
            }
            let envio = self.respostas.0.clone();
            let (ctx, texto) = (ctx.clone(), texto.to_string());
            std::thread::spawn(move || match api::guardar_mensagem(agente, &texto) {
                Ok(false) => {
                    let _ = envio.send(RespostaHistorico::NaoGuardada(agente, texto));
                    ctx.request_repaint();
                }
                Ok(true) => {}
                Err(e) => eprintln!("guardando a mensagem do agente {agente}: {e}"),
            });
        }
    }

    /// Setas e Esc do histórico, tiradas da fila antes de o campo ver. A seta
    /// para cima só entra na navegação com o cursor na primeira linha; já
    /// navegando, as duas setas andam em qualquer linha (um item antigo de
    /// várias linhas não prende a navegação). Com Shift, Ctrl ou Alt, nunca.
    fn teclas_do_historico(&mut self, ui: &egui::Ui, id: egui::Id, agente: i64) {
        let Some(historico) = self.historicos.get_mut(&agente) else { return };
        let ctx = ui.ctx();
        let sem_modificador = ui.input(|i| i.modifiers.is_none());
        if !sem_modificador {
            return;
        }
        let cursor = egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range()).map_or(self.rascunho.chars().count(), |r| r.primary.index.into());
        let antes: String = self.rascunho.chars().take(cursor).collect();
        let primeira_linha = !antes.contains('\n');
        let navegando = historico.navegando();
        let mut novo = None;
        let tecla = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if (navegando || (primeira_linha && historico.len() > 0)) && tecla(Key::ArrowUp) {
            novo = historico.subir(&self.rascunho);
        } else if navegando && tecla(Key::ArrowDown) {
            novo = historico.descer();
        } else if navegando && tecla(Key::Escape) {
            novo = historico.cancelar();
            // O Esc já tirou o foco da caixa; ele volta para continuar o rascunho.
            ctx.memory_mut(|m| m.request_focus(id));
        }
        if let Some(texto) = novo {
            self.rascunho = texto;
            // Cursor no fim do texto trazido.
            let mut estado = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
            let fim = egui::text::CCursor::new(self.rascunho.chars().count());
            estado.cursor.set_char_range(Some(egui::text::CCursorRange::one(fim)));
            estado.store(ctx, id);
        }
    }

    /// `teclado_livre`: nenhum diálogo, menu modal ou caixa flutuante está
    /// aberto por cima. Sem ele, a caixa não mexe no Enter (que confirma o diálogo).
    /// `microfone`: o estado do ditado, só com ele ligado no perfil.
    #[allow(clippy::too_many_arguments)]
    pub fn mostrar(
        &mut self,
        ui: &mut egui::Ui,
        area: egui::Rect,
        agentes: &[AgenteTela],
        foco: i64,
        tarefa: i64,
        teclado_livre: bool,
        microfone: Option<voz::Estado>,
    ) -> Option<Envio> {
        let p = cores();
        let id = egui::Id::new(ID);
        // O clique que pediu o foco (um botão da lousa, por exemplo) solta o
        // botão neste quadro, e o egui tiraria o foco de volta: pede no próximo.
        if self.focar && ui.input(|i| i.pointer.any_released()) {
            ui.ctx().request_repaint();
        } else if std::mem::take(&mut self.focar) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let com_foco = ui.memory(|m| m.has_focus(id));
        self.receber_historicos();
        self.ler_historico(ui.ctx(), foco);
        let navegando_antes = self.historicos.get(&foco).is_some_and(Historico::navegando);
        if com_foco || (self.tinha_foco && navegando_antes) {
            self.teclas_do_historico(ui, id, foco);
        }
        self.tinha_foco = ui.memory(|m| m.has_focus(id));
        let navegando = self.historicos.get(&foco).and_then(Historico::onde);
        // Enter envia; sai da fila antes de o campo ver, mesmo quando não dá
        // para enviar (nem envia nem quebra a linha). Shift+Enter e Ctrl+Enter
        // ficam para o campo, que quebra a linha.
        let mut enviar = com_foco && teclado_livre && ui.input_mut(|i| self.composicao.tirar_enters(&mut i.events));
        // O egui só avisa um Ctrl+V quando há texto para colar. Sem texto (só uma
        // imagem), o que chega é a tecla V sendo solta com o Ctrl ainda apertado.
        let (agora, colou_texto, soltou_ctrl_v) = ui.input(|i| {
            (
                i.time,
                i.events.iter().any(|e| matches!(e, Event::Paste(_))),
                i.events.iter().any(|e| matches!(e, Event::Key { key: Key::V, pressed: false, modifiers, .. } if modifiers.command)),
            )
        });
        if colou_texto {
            self.colou_texto_em = agora;
        }
        if com_foco && soltou_ctrl_v && agora - self.colou_texto_em > 0.5 {
            self.colar_imagem(ui.ctx(), tarefa);
        }
        while let Ok((de, caminhos)) = self.escolhidos.1.try_recv() {
            for c in caminhos {
                self.anexar_arquivo(ui.ctx(), de, &c);
            }
            self.focar = true;
        }

        let caixa = egui::Rect::from_min_size(area.min, vec2(area.width(), area.height() - ALTURA_DICA));
        // Navegando no histórico, a borda é a do foco, mais leve: o texto é um item antigo.
        let contorno = match (navegando, com_foco) {
            (Some(_), _) => egui::Stroke::new(1.5, p.destaque.gamma_multiply(0.55)),
            (None, true) => egui::Stroke::new(1.5, p.destaque),
            (None, false) => egui::Stroke::new(1.0, p.borda),
        };
        ui.painter().rect(caixa, CornerRadius::same(20), p.superficie_alta, contorno, egui::StrokeKind::Inside);

        let mut interno = caixa.shrink2(vec2(12.0, 10.0));
        if !self.anexos.is_empty() {
            let fileira = egui::Rect::from_min_size(interno.min + vec2(4.0, 2.0), vec2(interno.width(), LADO_MINIATURA));
            self.miniaturas(ui, fileira);
            interno.min.y += LADO_MINIATURA + 10.0;
        }
        let barra = egui::Rect::from_min_max(egui::pos2(interno.left(), interno.bottom() - ALTURA_BARRA + 8.0), interno.max);
        let area_campo = egui::Rect::from_min_max(interno.min, egui::pos2(interno.right(), barra.top()));

        let em_foco = agentes.iter().find(|a| a.id == foco).map_or_else(String::new, |a| format!("{} · {}", a.nome(), a.papel));
        // Só um agente rodando recebe mensagem: o texto de um parado se perderia.
        let destinos: Vec<i64> = agentes.iter().filter(|a| a.ativo && (self.para_todos || a.id == foco)).map(|a| a.id).collect();
        let tem_conteudo = !self.rascunho.trim().is_empty() || !self.anexos.is_empty();
        let pode_enviar = tem_conteudo && !destinos.is_empty();

        // Em cima, o campo na largura toda.
        let mut acima = ui.new_child(egui::UiBuilder::new().max_rect(area_campo).layout(egui::Layout::top_down(egui::Align::Min)));
        let dica = if self.para_todos { "Mensagem para todos os agentes da tarefa".to_string() } else { format!("Mensagem para {em_foco}") };
        let campo = egui::TextEdit::multiline(&mut self.rascunho)
            .id(id)
            .return_key(teclas::quebra_de_linha())
            // A margem vai na moldura: com uma moldura dada, o TextEdit ignora `.margin()`.
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 6)))
            .desired_rows(1)
            .desired_width(area_campo.width())
            .font(egui::FontId::proportional(14.5))
            .hint_text(dica);
        let saida_campo = egui::ScrollArea::vertical()
            .id_salt(id.with("rolagem"))
            .max_height(area_campo.height())
            .auto_shrink([false, true])
            .stick_to_bottom(true)
            .show(&mut acima, |ui| campo.show(ui))
            .inner;
        self.linhas_vistas = saida_campo.galley.rows.len().max(1);
        let resposta_campo = saida_campo.response;
        if resposta_campo.changed() {
            // Qualquer edição encerra a navegação: o texto vira o rascunho.
            if let Some(h) = self.historicos.get_mut(&foco) {
                h.editou();
            }
            self.aviso_historico = None;
        }
        // Clicar na folga da caixa também leva o teclado para o campo. Só na
        // sobra embaixo dele: por cima do texto, engolia o clique e o cursor
        // não ia para onde se clicou.
        let folga = area_campo.with_min_y(resposta_campo.rect.bottom());
        if folga.is_positive() && ui.interact(folga, id.with("folga"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::Text).clicked() {
            ui.memory_mut(|m| m.request_focus(id));
        }

        // Embaixo, a barra: anexar e para quem vai à esquerda; o microfone e o enviar à direita.
        let mut baixo = ui.new_child(egui::UiBuilder::new().max_rect(barra).layout(egui::Layout::left_to_right(egui::Align::Center)));
        baixo.spacing_mut().item_spacing.x = 6.0;
        if botao_redondo(&mut baixo, tema::Icone::Imagem, false, true)
            .on_hover_text("Anexar imagens (PNG) do computador; para colar uma copiada, Ctrl+V")
            .clicked()
        {
            self.escolher_imagens(ui.ctx(), tarefa);
        }
        if agentes.len() > 1
            && let Some(i) = tema::segmentado(&mut baixo, &["Um agente", "Todos"], usize::from(self.para_todos))
        {
            self.para_todos = i == 1;
        }
        baixo.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if botao_enviar(ui, pode_enviar).on_hover_text("Enviar (Enter)").clicked() {
                enviar = true;
            }
            if let Some(estado) = microfone {
                self.clicou_microfone |= botao_microfone(ui, estado).clicked();
            }
        });

        let parou = if self.para_todos {
            "Nenhum agente da tarefa está rodando. Inicie um para mandar mensagens."
        } else {
            "O agente parou. Inicie de novo para mandar mensagens."
        };
        let tem_historico = self.tamanho_historico(foco) > 0;
        let (texto_dica, cor_dica) = match (&self.aviso, navegando, &self.aviso_historico) {
            // O microfone aberto aparece sempre: é o aviso de que algo está ouvindo.
            _ if microfone.is_some_and(voz::Estado::ouvindo) => {
                ("● Microfone ligado · clique no microfone (ou solte o atalho) para transcrever".to_string(), p.erro)
            }
            _ if microfone == Some(voz::Estado::Transcrevendo) => ("Transcrevendo aqui no computador…".to_string(), p.suave),
            (Some(aviso), _, _) => (aviso.clone(), p.erro),
            (None, _, _) if destinos.is_empty() => (parou.to_string(), p.alerta),
            (None, Some((n, total)), _) => (format!("Mensagem {n} de {total} · ↓ mais nova · Esc volta ao rascunho"), p.suave),
            (None, None, Some(aviso)) => (aviso.clone(), p.alerta),
            (None, None, None) => {
                let fonte = egui::FontId::proportional(11.5);
                let cabe = |t: &str| ui.painter().layout_no_wrap(t.to_string(), fonte.clone(), p.suave).size().x <= caixa.width() - 28.0;
                (dica_das_teclas(tem_historico, cabe), p.suave)
            }
        };
        ui.painter().text(
            egui::pos2(caixa.left() + 14.0, caixa.bottom() + 12.0),
            egui::Align2::LEFT_CENTER,
            texto_dica,
            egui::FontId::proportional(11.5),
            cor_dica,
        );

        if !(enviar && pode_enviar) {
            return None;
        }
        let mut texto = self.rascunho.trim().to_string();
        // Só o que foi digitado entra no histórico (o caminho de uma imagem antiga não serve de novo).
        self.guardar_no_historico(ui.ctx(), &destinos, &texto);
        self.aviso_historico = None;
        if !self.anexos.is_empty() {
            let caminhos: Vec<String> = self.anexos.iter().map(|a| a.caminho.clone()).collect();
            let rotulo = if caminhos.len() == 1 { "Imagem anexada:" } else { "Imagens anexadas:" };
            texto = format!("{texto}\n\n{rotulo}\n{}", caminhos.join("\n")).trim().to_string();
        }
        self.rascunho.clear();
        self.anexos.clear();
        self.aviso = None;
        ui.memory_mut(|m| m.request_focus(id));
        Some(Envio { destinos, texto })
    }

    fn miniaturas(&mut self, ui: &mut egui::Ui, fileira: egui::Rect) {
        let p = cores();
        let mut remover = None;
        for (i, anexo) in self.anexos.iter().enumerate() {
            let caixa = egui::Rect::from_min_size(fileira.min + vec2(i as f32 * (LADO_MINIATURA + 8.0), 0.0), vec2(LADO_MINIATURA, LADO_MINIATURA));
            let tamanho = anexo.miniatura.size_vec2();
            // Preenche o quadrado cortando o excesso, sem distorcer a imagem.
            let escala = (LADO_MINIATURA / tamanho.x).max(LADO_MINIATURA / tamanho.y);
            let visivel = vec2(LADO_MINIATURA / (tamanho.x * escala), LADO_MINIATURA / (tamanho.y * escala));
            let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), visivel);
            egui::Image::new(&anexo.miniatura).uv(uv).corner_radius(8).paint_at(ui, caixa);
            ui.painter().rect_stroke(caixa, 8, egui::Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
            let x = egui::Rect::from_center_size(caixa.right_top() + vec2(-6.0, 6.0), vec2(18.0, 18.0));
            let resposta = ui.interact(x, ui.id().with(("remover-anexo", i)), egui::Sense::click()).on_hover_text("Tirar imagem");
            ui.painter().circle_filled(x.center(), 9.0, if resposta.hovered() { p.erro } else { p.texto.gamma_multiply(0.75) });
            ui.painter().text(x.center(), egui::Align2::CENTER_CENTER, "×", egui::FontId::proportional(13.0), p.superficie_alta);
            if resposta.clicked() {
                remover = Some(i);
            }
        }
        if let Some(i) = remover {
            let anexo = self.anexos.remove(i);
            let _ = crate::api::remover_anexo(anexo.id);
        }
    }

    /// Abre o seletor de arquivos numa thread (ele trava enquanto está
    /// aberto); o que for escolhido volta pelo canal e é anexado no quadro seguinte.
    fn escolher_imagens(&self, ctx: &egui::Context, tarefa: i64) {
        let envio = self.escolhidos.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let escolhidos = rfd::FileDialog::new().set_title("Anexar imagens").add_filter("Imagem PNG", &["png", "PNG"]).pick_files().unwrap_or_default();
            if !escolhidos.is_empty() {
                let _ = envio.send((tarefa, escolhidos));
                ctx.request_repaint();
            }
        });
    }

    /// Anexa um PNG do disco, como a colagem: vai ao núcleo e a miniatura fica na caixa.
    fn anexar_arquivo(&mut self, ctx: &egui::Context, tarefa: i64, caminho: &std::path::Path) {
        let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let lido = std::fs::read(caminho).map_err(|e| e.to_string()).and_then(|png| crate::registro::decodificar(&png, None).map(|img| (png, img)));
        let (png, imagem) = match lido {
            Ok(x) => x,
            Err(e) => {
                self.aviso = Some(format!("Não consegui abrir {nome}: só PNG ({e})"));
                return;
            }
        };
        if imagem.width() * imagem.height() > MAIOR_IMAGEM {
            self.aviso = Some(format!("{nome} é grande demais para anexar."));
            return;
        }
        match crate::api::anexar(tarefa, "mensagem", None, &png) {
            Ok(anexo) => {
                let miniatura = ctx.load_texture(format!("anexo-{}", anexo.id), imagem, TextureOptions::LINEAR);
                self.anexos.push(Anexo { id: anexo.id, caminho: anexo.caminho, miniatura });
                self.aviso = None;
            }
            Err(e) => self.aviso = Some(format!("Não consegui anexar {nome}: {e}")),
        }
    }

    fn colar_imagem(&mut self, ctx: &egui::Context, tarefa: i64) {
        let Ok(mut area) = arboard::Clipboard::new() else {
            return;
        };
        // Sem imagem na área de transferência é uma colagem de texto comum.
        let Ok(imagem) = area.get_image() else { return };
        if imagem.width * imagem.height > MAIOR_IMAGEM {
            self.aviso = Some("Imagem grande demais para anexar.".into());
            return;
        }
        let enviado = codificar_png(&imagem).and_then(|png| crate::api::anexar(tarefa, "mensagem", None, &png));
        match enviado {
            Ok(anexo) => {
                let cor = ColorImage::from_rgba_unmultiplied([imagem.width, imagem.height], &imagem.bytes);
                let miniatura = ctx.load_texture(format!("anexo-{}", anexo.id), cor, TextureOptions::LINEAR);
                self.anexos.push(Anexo { id: anexo.id, caminho: anexo.caminho, miniatura });
                self.aviso = None;
            }
            Err(e) => self.aviso = Some(format!("Não consegui anexar a imagem: {e}")),
        }
    }
}

/// O microfone ao lado do Enviar, uma pílula escura como a do ditado nos
/// apps de conversa: vermelha enquanto ouve, apagada enquanto transcreve.
/// Sem animação: a tela parada não redesenha.
fn botao_microfone(ui: &mut egui::Ui, estado: voz::Estado) -> egui::Response {
    let p = cores();
    let (rect, resposta) = ui.allocate_exact_size(vec2(48.0, 32.0), egui::Sense::click());
    let em_cima = resposta.hovered();
    let (fundo, cor, dica) = match estado {
        voz::Estado::Parado => (
            if em_cima { tema::misturar(p.texto, p.fundo, 0.15) } else { p.texto },
            p.fundo,
            format!("Ditar · clique para começar e de novo para parar, ou segure {}", voz::ATALHO),
        ),
        voz::Estado::Abrindo | voz::Estado::Ouvindo => (p.erro, egui::Color32::WHITE, "Parar e transcrever".to_string()),
        voz::Estado::Transcrevendo => (p.realce, p.suave, "Transcrevendo…".to_string()),
    };
    ui.painter().rect_filled(rect, CornerRadius::same(16), fundo);
    tema::desenhar_icone(ui.painter(), rect.center(), tema::Icone::Microfone, cor);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(dica)
}

/// O enviar: um círculo na cor do botão principal com a seta para cima;
/// apagado enquanto não há o que mandar.
fn botao_enviar(ui: &mut egui::Ui, ativo: bool) -> egui::Response {
    let p = cores();
    let (rect, resposta) = ui.allocate_exact_size(vec2(32.0, 32.0), if ativo { egui::Sense::click() } else { egui::Sense::hover() });
    let fundo = match (ativo, resposta.hovered()) {
        (false, _) => p.realce,
        (true, true) => tema::misturar(tema::cor_do_botao_principal(), egui::Color32::WHITE, 0.12),
        (true, false) => tema::cor_do_botao_principal(),
    };
    let cor = if ativo { egui::Color32::WHITE } else { p.suave };
    let c = rect.center();
    ui.painter().circle_filled(c, 16.0, fundo);
    let traco = egui::Stroke::new(1.8, cor);
    ui.painter().line_segment([c + vec2(0.0, 6.0), c + vec2(0.0, -6.0)], traco);
    ui.painter().line_segment([c + vec2(-5.0, -1.0), c + vec2(0.0, -6.0)], traco);
    ui.painter().line_segment([c + vec2(5.0, -1.0), c + vec2(0.0, -6.0)], traco);
    if ativo { resposta.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resposta }
}

/// Um botão redondo só com ícone e a borda fina, como os da barra da
/// referência (anexar).
fn botao_redondo(ui: &mut egui::Ui, icone: tema::Icone, aceso: bool, ativo: bool) -> egui::Response {
    let p = cores();
    let (rect, resposta) = ui.allocate_exact_size(vec2(32.0, 32.0), if ativo { egui::Sense::click() } else { egui::Sense::hover() });
    let fundo = if aceso || (ativo && resposta.hovered()) { p.realce } else { egui::Color32::TRANSPARENT };
    ui.painter().circle(rect.center(), 15.5, fundo, egui::Stroke::new(1.0, p.borda));
    tema::desenhar_icone(ui.painter(), rect.center(), icone, if ativo { p.texto } else { p.suave });
    if ativo { resposta.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resposta }
}

/// A dica das teclas embaixo da caixa, cortada pelo tamanho (nunca com "…"):
/// sai primeiro o Ctrl+V, depois a seta. "Enter envia · Shift+Enter nova
/// linha" fica sempre.
fn dica_das_teclas(tem_historico: bool, cabe: impl Fn(&str) -> bool) -> String {
    let opcoes: &[&str] = if tem_historico {
        &["Enter envia · Shift+Enter nova linha · ↑ anteriores · Ctrl+V imagem", "Enter envia · Shift+Enter nova linha · ↑ anteriores"]
    } else {
        &["Enter envia · Shift+Enter nova linha · Ctrl+V cola imagens"]
    };
    opcoes.iter().find(|t| cabe(t)).map_or("Enter envia · Shift+Enter nova linha", |t| t).to_string()
}

/// Codifica a imagem colada como PNG, para enviar ao núcleo.
fn codificar_png(imagem: &arboard::ImageData) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    let mut codificador = png::Encoder::new(&mut png, imagem.width as u32, imagem.height as u32);
    codificador.set_color(png::ColorType::Rgba);
    codificador.set_depth(png::BitDepth::Eight);
    let mut escritor = codificador.write_header().map_err(|e| e.to_string())?;
    escritor.write_image_data(&imagem.bytes).map_err(|e| e.to_string())?;
    escritor.finish().map_err(|e| e.to_string())?;
    Ok(png)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn historico() -> Historico {
        Historico::novo(vec!["terceira".into(), "segunda\ncom duas linhas".into(), "primeira".into()])
    }

    #[test]
    fn sobe_e_desce_guardando_o_rascunho() {
        let mut h = historico();
        assert_eq!(h.subir("meu rascunho").as_deref(), Some("terceira"));
        assert_eq!(h.onde(), Some((1, 3)));
        assert_eq!(h.subir("terceira").as_deref(), Some("segunda\ncom duas linhas"));
        assert_eq!(h.subir("x").as_deref(), Some("primeira"));
        // Na mais antiga, fica nela.
        assert_eq!(h.subir("primeira"), None);
        assert_eq!(h.onde(), Some((3, 3)));
        assert_eq!(h.descer().as_deref(), Some("segunda\ncom duas linhas"));
        assert_eq!(h.descer().as_deref(), Some("terceira"));
        // Depois da mais nova, volta o rascunho e a navegação acaba.
        assert_eq!(h.descer().as_deref(), Some("meu rascunho"));
        assert!(!h.navegando());
        assert_eq!(h.descer(), None);
    }

    #[test]
    fn esc_devolve_o_rascunho() {
        let mut h = historico();
        h.subir("rascunho");
        h.subir("terceira");
        assert_eq!(h.cancelar().as_deref(), Some("rascunho"));
        assert!(!h.navegando());
        assert_eq!(h.cancelar(), None);
    }

    #[test]
    fn editar_encerra_a_navegacao() {
        let mut h = historico();
        h.subir("rascunho");
        h.editou();
        assert!(!h.navegando());
        // A próxima seta para cima guarda o texto editado como rascunho.
        assert_eq!(h.subir("terceira editada").as_deref(), Some("terceira"));
        assert_eq!(h.cancelar().as_deref(), Some("terceira editada"));
    }

    #[test]
    fn lista_vazia_nao_navega() {
        let mut h = Historico::default();
        assert_eq!(h.subir("x"), None);
        assert!(!h.navegando());
        assert_eq!(h.descer(), None);
    }

    /// Roda um quadro da caixa com estes eventos e devolve o que ela enviou.
    fn quadro(ctx: &egui::Context, c: &mut Compositor, eventos: Vec<Event>, livre: bool) -> Option<Envio> {
        quadro_com_microfone(ctx, c, eventos, livre, None)
    }

    fn quadro_com_microfone(ctx: &egui::Context, c: &mut Compositor, eventos: Vec<Event>, livre: bool, microfone: Option<voz::Estado>) -> Option<Envio> {
        let agentes = [AgenteTela {
            id: 0,
            ferramenta: "claude".into(),
            papel: "dev".into(),
            ativo: true,
            estado: crate::dados::EstadoAgente::Trabalhando,
            motivo: String::new(),
            desde: String::new(),
            desde_em: String::new(),
            fim: None,
            erro_visto: false,
        }];
        let entrada =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 400.0))), events: eventos, ..Default::default() };
        let mut envio = None;
        let mut saida = ctx.run_ui(entrada, |ui| {
            let area = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), vec2(800.0, c.altura()));
            envio = c.mostrar(ui, area, &agentes, 0, 1, livre, microfone);
        });
        saida.textures_delta.clear();
        envio
    }

    #[test]
    fn o_texto_ditado_entra_no_rascunho_e_nao_e_enviado() {
        let ctx = egui::Context::default();
        tema::instalar(&ctx);
        let mut c = Compositor::default();
        quadro_com_microfone(&ctx, &mut c, vec![Event::Text("x".into())], true, Some(voz::Estado::Parado));
        c.rascunho = "Veja isto:".into();
        c.ditar("  rode os testes de novo. ");
        assert_eq!(c.rascunho, "Veja isto: rode os testes de novo.");
        assert!(c.focar);
        // Os quadros seguintes (com o microfone ouvindo ou transcrevendo) não enviam nada sozinhos.
        for estado in [voz::Estado::Ouvindo, voz::Estado::Transcrevendo, voz::Estado::Parado] {
            assert!(quadro_com_microfone(&ctx, &mut c, vec![], true, Some(estado)).is_none());
        }
        assert_eq!(c.rascunho, "Veja isto: rode os testes de novo.");
        assert!(!c.clicou_microfone);
    }

    fn tecla(modifiers: Modifiers) -> Event {
        Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    #[test]
    fn enter_envia_e_shift_enter_quebra_a_linha() {
        let ctx = egui::Context::default();
        tema::instalar(&ctx);
        let mut c = Compositor { focar: true, ..Default::default() };
        // Dois quadros para o foco chegar ao campo.
        quadro(&ctx, &mut c, vec![], true);
        quadro(&ctx, &mut c, vec![], true);
        assert!(Compositor::com_foco(&ctx));
        quadro(&ctx, &mut c, vec![Event::Text("a".into()), tecla(Modifiers::SHIFT), Event::Text("b".into())], true);
        assert_eq!(c.rascunho, "a\nb");
        // Colar texto com várias linhas não envia.
        assert!(quadro(&ctx, &mut c, vec![Event::Paste("\nc\nd".into())], true).is_none());
        assert_eq!(c.rascunho, "a\nb\nc\nd");
        // Com um diálogo aberto, o Enter é dele.
        assert!(quadro(&ctx, &mut c, vec![tecla(Modifiers::NONE)], false).is_none());
        // Composição de acento: o Enter não envia.
        let preedit = Event::Ime(egui::ImeEvent::Preedit { text: "´".into(), active_range_chars: None });
        assert!(quadro(&ctx, &mut c, vec![preedit, tecla(Modifiers::NONE)], true).is_none());
        assert!(quadro(&ctx, &mut c, vec![Event::Ime(egui::ImeEvent::Commit(String::new()))], true).is_none());
        // Alt+Enter não faz nada.
        assert!(quadro(&ctx, &mut c, vec![tecla(Modifiers::ALT)], true).is_none());
        assert_eq!(c.rascunho, "a\nb\nc\nd");
        let envio = quadro(&ctx, &mut c, vec![tecla(Modifiers::NONE)], true).expect("Enter envia");
        assert_eq!((envio.texto.as_str(), envio.destinos.as_slice()), ("a\nb\nc\nd", &[0][..]));
        assert!(c.rascunho.is_empty());
        // Caixa vazia: o Enter não envia nem quebra a linha.
        assert!(quadro(&ctx, &mut c, vec![tecla(Modifiers::NONE)], true).is_none());
        assert!(c.rascunho.is_empty());
        // Ctrl+Enter quebra a linha, como o Shift+Enter.
        quadro(&ctx, &mut c, vec![Event::Text("oi".into())], true);
        assert!(quadro(&ctx, &mut c, vec![tecla(Modifiers::CTRL)], true).is_none());
        assert_eq!(c.rascunho, "oi\n");
    }

    #[test]
    fn clicar_no_texto_leva_o_cursor_ate_ali() {
        let ctx = egui::Context::default();
        tema::instalar(&ctx);
        let mut c = Compositor { focar: true, ..Default::default() };
        quadro(&ctx, &mut c, vec![], true);
        quadro(&ctx, &mut c, vec![Event::Text("fim da frase".into())], true);
        let clicar = |c: &mut Compositor, pos: egui::Pos2| {
            let botao = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            quadro(&ctx, c, vec![Event::PointerMoved(pos)], true);
            quadro(&ctx, c, vec![botao(true)], true);
            quadro(&ctx, c, vec![botao(false)], true);
        };
        // Logo no começo da primeira letra.
        clicar(&mut c, egui::pos2(29.0, 35.0));
        quadro(&ctx, &mut c, vec![Event::Text("O ".into())], true);
        assert_eq!(c.rascunho, "O fim da frase");
        // Na folga embaixo do texto, o teclado continua no campo.
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::new(ID)));
        clicar(&mut c, egui::pos2(300.0, 57.0));
        assert!(Compositor::com_foco(&ctx));
    }

    #[test]
    fn dica_corta_pelo_tamanho() {
        assert_eq!(dica_das_teclas(true, |_| true), "Enter envia · Shift+Enter nova linha · ↑ anteriores · Ctrl+V imagem");
        assert_eq!(dica_das_teclas(true, |t| !t.contains("Ctrl+V")), "Enter envia · Shift+Enter nova linha · ↑ anteriores");
        assert_eq!(dica_das_teclas(true, |_| false), "Enter envia · Shift+Enter nova linha");
        assert_eq!(dica_das_teclas(false, |_| true), "Enter envia · Shift+Enter nova linha · Ctrl+V cola imagens");
        assert_eq!(dica_das_teclas(false, |_| false), "Enter envia · Shift+Enter nova linha");
    }

    #[test]
    fn enviada_entra_na_frente_sem_repetir() {
        let mut h = historico();
        h.subir("x");
        h.acrescentar("nova");
        assert!(!h.navegando());
        h.acrescentar("nova");
        assert_eq!(h.len(), 4);
        assert_eq!(h.subir("").as_deref(), Some("nova"));
        h.desfazer("outra");
        assert_eq!(h.len(), 4);
        h.desfazer("nova");
        assert_eq!(h.len(), 3);
        let mut cheio = Historico::novo((0..MAX_HISTORICO).map(|i| i.to_string()).collect());
        cheio.acrescentar("mais uma");
        assert_eq!(cheio.len(), MAX_HISTORICO);
    }
}
