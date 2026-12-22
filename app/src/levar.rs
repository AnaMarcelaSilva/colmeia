//! Levar a Colmeia para outra máquina: escolher o que vai num arquivo
//! .colmeia (perfis, workspaces, tarefas, bancos, conhecimento, rotinas,
//! comandos, conversas e, com senha, as senhas dos bancos e as contas de IA)
//! e, do outro lado, trazer o arquivo numa Colmeia nova.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

use eframe::egui::{self, RichText, Stroke, vec2};

use crate::api;
use crate::tema::{self, cores};

/// O que a tela pede ao fim de um quadro.
pub enum Fim {
    Continua,
    Fechar,
}

fn campo_senha(ui: &mut egui::Ui, rotulo: &str, texto: &mut String, dica: &str) -> egui::Response {
    ui.label(RichText::new(rotulo).color(cores().suave).size(12.5));
    ui.add_space(2.0);
    caixa(ui, texto, dica, true)
}

/// O campo de texto sem rótulo em cima (a pasta de cada projeto).
fn caixa(ui: &mut egui::Ui, texto: &mut String, dica: &str, senha: bool) -> egui::Response {
    let p = cores();
    let largura = ui.available_width();
    egui::Frame::new()
        .fill(tema::fundo_campo(p, false))
        .stroke(Stroke::new(1.0, p.borda))
        .corner_radius(egui::CornerRadius::same(tema::RAIO_CONTROLE))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(texto)
                    .password(senha)
                    .frame(egui::Frame::NONE)
                    .desired_width(largura - 22.0)
                    .font(egui::FontId::proportional(14.0))
                    .hint_text(RichText::new(dica).color(p.suave)),
            )
        })
        .inner
}

fn titulo_secao(ui: &mut egui::Ui, texto: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(texto).font(tema::forte(13.5)).color(cores().texto));
    ui.add_space(6.0);
}

fn megabytes(bytes: i64) -> String {
    if bytes < 1 << 20 { format!("{} KB", (bytes / 1024).max(1)) } else { format!("{:.0} MB", bytes as f64 / (1 << 20) as f64) }
}

/// "15/12/2026" -> "2026-12-15"; vazio é vazio; data incompleta é erro.
fn data_iso(texto: &str) -> Result<String, String> {
    if texto.trim().is_empty() {
        return Ok(String::new());
    }
    let partes: Vec<&str> = texto.split('/').collect();
    match partes.as_slice() {
        [d, m, a] if d.len() == 2 && m.len() == 2 && a.len() == 4 => {
            let (dia, mes): (u32, u32) = (d.parse().unwrap_or(0), m.parse().unwrap_or(0));
            if !(1..=31).contains(&dia) || !(1..=12).contains(&mes) {
                return Err("A data das concluídas não existe.".into());
            }
            Ok(format!("{a}-{m}-{d}"))
        }
        _ => Err("Complete a data das concluídas (dd/mm/aaaa) ou deixe vazia.".into()),
    }
}

fn hoje() -> String {
    crate::sistema::hoje()
}

fn coluna_legivel(c: &str) -> &'static str {
    match c {
        "backlog" => "Backlog",
        "trabalhando" => "Trabalhando",
        "aguardando" => "Aguardando",
        "revisao" => "Revisão",
        _ => "Concluída",
    }
}

// ----------------------------------------------------------------- Levar

type RespostaLevar = Result<api::Manifesto, String>;

enum EstadoLevar {
    Escolhendo,
    Gerando,
    Pronto(api::Manifesto),
}

pub struct Levar {
    conteudo: Option<api::ConteudoParaLevar>,
    perfis: HashSet<i64>,
    workspaces: HashSet<i64>,
    fora: HashSet<i64>,
    abertos: HashSet<i64>,
    desde: String,
    bancos: bool,
    senhas: bool,
    conhecimento: bool,
    rotinas: bool,
    comandos: bool,
    conversas: bool,
    contas: bool,
    senha: String,
    senha2: String,
    destino: String,
    estado: EstadoLevar,
    erro: Option<String>,
    canal: (mpsc::Sender<RespostaLevar>, mpsc::Receiver<RespostaLevar>),
}

impl Levar {
    pub fn new() -> Self {
        let (conteudo, erro) = match api::conteudo_para_levar() {
            Ok(c) => (Some(c), None),
            Err(e) => (None, Some(e)),
        };
        let mut perfis = HashSet::new();
        let mut workspaces = HashSet::new();
        let mut destino = String::new();
        if let Some(c) = &conteudo {
            for p in &c.perfis {
                perfis.insert(p.id);
                workspaces.extend(p.workspaces.iter().map(|w| w.id));
            }
            destino = std::path::Path::new(&c.pasta).join(format!("colmeia-{}.colmeia", hoje())).to_string_lossy().into_owned();
        }
        Levar {
            conteudo,
            perfis,
            workspaces,
            fora: HashSet::new(),
            abertos: HashSet::new(),
            desde: String::new(),
            bancos: true,
            senhas: true,
            conhecimento: true,
            rotinas: true,
            comandos: true,
            conversas: true,
            contas: false,
            senha: String::new(),
            senha2: String::new(),
            destino,
            estado: EstadoLevar::Escolhendo,
            erro,
            canal: mpsc::channel(),
        }
    }

    #[cfg(test)]
    pub fn de_teste(conteudo: api::ConteudoParaLevar) -> Self {
        let mut l = Levar::new_sem_api();
        for p in &conteudo.perfis {
            l.perfis.insert(p.id);
            l.workspaces.extend(p.workspaces.iter().map(|w| w.id));
        }
        l.abertos.insert(conteudo.perfis[0].workspaces[0].id);
        l.destino = "/home/voce/colmeia-2026-12-15.colmeia".into();
        l.conteudo = Some(conteudo);
        l.erro = None;
        l
    }

    #[cfg(test)]
    fn new_sem_api() -> Self {
        Levar {
            conteudo: None,
            perfis: HashSet::new(),
            workspaces: HashSet::new(),
            fora: HashSet::new(),
            abertos: HashSet::new(),
            desde: String::new(),
            bancos: true,
            senhas: true,
            conhecimento: true,
            rotinas: true,
            comandos: true,
            conversas: true,
            contas: false,
            senha: String::new(),
            senha2: String::new(),
            destino: String::new(),
            estado: EstadoLevar::Escolhendo,
            erro: None,
            canal: mpsc::channel(),
        }
    }

    fn precisa_senha(&self) -> bool {
        (self.bancos && self.senhas) || self.contas
    }

    pub fn mostrar(&mut self, ui: &mut egui::Ui) -> Fim {
        let p = cores();
        if let Ok(r) = self.canal.1.try_recv() {
            match r {
                Ok(m) => self.estado = EstadoLevar::Pronto(m),
                Err(e) => {
                    self.estado = EstadoLevar::Escolhendo;
                    self.erro = Some(e);
                }
            }
        }
        tema::cabecalho(ui, "Levar a Colmeia", "Gera um arquivo .colmeia com o que você escolher, para trazer numa Colmeia de outro computador.");
        if let EstadoLevar::Pronto(m) = &self.estado {
            ui.add_space(16.0);
            ui.label(RichText::new(format!("Pronto: {} ({}).", self.destino, megabytes(m.bytes))).color(p.ok).size(13.5));
            ui.add_space(6.0);
            let mut partes = vec![format!("{} tarefas", m.tarefas), format!("{} projetos", m.projetos.len()), format!("{} imagens", m.anexos)];
            if m.paginas > 0 {
                partes.push(format!("{} páginas", m.paginas));
            }
            if m.conversas > 0 {
                partes.push(format!("{} conversas", m.conversas));
            }
            if m.senhas > 0 {
                partes.push(format!("{} senhas de banco", m.senhas));
            }
            if m.contas > 0 {
                partes.push(format!("{} contas de IA", m.contas));
            }
            ui.label(RichText::new(partes.join(" · ")).color(p.suave).size(12.5));
            ui.add_space(6.0);
            ui.label(
                RichText::new("No outro computador, instale a Colmeia e escolha \"Trazer de outra Colmeia\" na primeira tela. O código dos projetos não vai no arquivo: clone os repositórios lá.")
                    .color(p.suave)
                    .size(12.5),
            );
            let mut fim = Fim::Continua;
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                if tema::botao_secundario(ui, "Abrir a pasta").clicked()
                    && let Some(pasta) = std::path::Path::new(&self.destino).parent()
                {
                    let _ = crate::sistema::abrir_pasta(&pasta.to_string_lossy());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tema::botao_principal(ui, "Fechar", true).clicked() {
                        fim = Fim::Fechar;
                    }
                });
            });
            return fim;
        }
        let gerando = matches!(self.estado, EstadoLevar::Gerando);
        let Some(conteudo) = self.conteudo.clone() else {
            if let Some(e) = &self.erro {
                ui.add_space(12.0);
                ui.label(RichText::new(e).color(p.erro).size(13.0));
            }
            return if tema::botao_secundario(ui, "Fechar").clicked() { Fim::Fechar } else { Fim::Continua };
        };

        titulo_secao(ui, "O que vai");
        egui::Frame::new().fill(tema::misturar(p.superficie, p.texto, 0.03)).corner_radius(10).inner_margin(12).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("levar-arvore").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                for perfil in &conteudo.perfis {
                    let mut marcado = self.perfis.contains(&perfil.id);
                    if tema::caixa_marcar(ui, &format!("Perfil {}", perfil.nome), &mut marcado).changed() {
                        if marcado {
                            self.perfis.insert(perfil.id);
                        } else {
                            self.perfis.remove(&perfil.id);
                        }
                    }
                    if !marcado {
                        continue;
                    }
                    for w in &perfil.workspaces {
                        ui.horizontal(|ui| {
                            ui.add_space(26.0);
                            let mut ws = self.workspaces.contains(&w.id);
                            let fora = w.tarefas.iter().filter(|t| self.fora.contains(&t.id)).count();
                            let projetos = if w.projetos == 1 { "1 projeto".to_string() } else { format!("{} projetos", w.projetos) };
                            let rotulo = format!("{} · {projetos} · {} de {} tarefas", w.nome, w.tarefas.len() - fora, w.tarefas.len());
                            if tema::caixa_marcar(ui, &rotulo, &mut ws).changed() {
                                if ws {
                                    self.workspaces.insert(w.id);
                                } else {
                                    self.workspaces.remove(&w.id);
                                }
                            }
                            if ws && !w.tarefas.is_empty() {
                                let aberto = self.abertos.contains(&w.id);
                                let texto = if aberto { "Fechar a lista" } else { "Escolher tarefas" };
                                if ui
                                    .add(egui::Label::new(RichText::new(texto).color(p.destaque).size(12.5)).sense(egui::Sense::click()))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    if aberto {
                                        self.abertos.remove(&w.id);
                                    } else {
                                        self.abertos.insert(w.id);
                                    }
                                }
                            }
                        });
                        if !self.workspaces.contains(&w.id) || !self.abertos.contains(&w.id) {
                            continue;
                        }
                        for t in &w.tarefas {
                            ui.horizontal(|ui| {
                                ui.add_space(52.0);
                                let mut vai = !self.fora.contains(&t.id);
                                let dia = t.atualizada_em.get(..10).map(|d| format!("{}/{}", &d[8..10], &d[5..7])).unwrap_or_default();
                                let rotulo = format!("{} · {} · {} · {}", t.titulo, t.projeto, coluna_legivel(&t.coluna), dia);
                                if tema::caixa_marcar(ui, &rotulo, &mut vai).changed() {
                                    if vai {
                                        self.fora.remove(&t.id);
                                    } else {
                                        self.fora.insert(t.id);
                                    }
                                }
                            });
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.set_width(220.0);
                tema::campo_mascarado(ui, "Concluídas desde", &mut self.desde, "todas", crate::mascara::Mascara::Data);
            });
            ui.add_space(12.0);
            ui.label(RichText::new("As tarefas abertas vão sempre (a não ser as desmarcadas). Vazio leva todas as concluídas.").color(p.suave).size(12.0));
        });

        let (mut bancos, mut conhecimento, mut rotinas, mut comandos, mut contas_ia) = (0, 0, 0, 0, 0);
        for perfil in conteudo.perfis.iter().filter(|p| self.perfis.contains(&p.id)) {
            bancos += perfil.bancos;
            conhecimento += perfil.conhecimento;
            rotinas += perfil.rotinas;
            comandos += perfil.comandos;
            contas_ia += perfil.contas_ia;
        }
        titulo_secao(ui, "Junto");
        ui.columns(2, |c| {
            tema::caixa_marcar(&mut c[0], &format!("Conexões de banco ({bancos})"), &mut self.bancos);
            let mut senhas = self.senhas && self.bancos;
            if tema::caixa_marcar_com(&mut c[0], "Senhas dos bancos", &mut senhas, self.bancos && conteudo.chaveiro).changed() {
                self.senhas = senhas;
            }
            tema::caixa_marcar(&mut c[0], &format!("Conhecimento ({conhecimento})"), &mut self.conhecimento);
            tema::caixa_marcar(&mut c[0], &format!("Rotinas ({rotinas})"), &mut self.rotinas);
            tema::caixa_marcar(&mut c[1], &format!("Comandos ({comandos})"), &mut self.comandos);
            tema::caixa_marcar(&mut c[1], "Conversas do Claude Code", &mut self.conversas)
                .on_hover_text("Para \"Retomar conversa\" funcionar no outro computador");
            tema::caixa_marcar_com(&mut c[1], &format!("Contas de IA ({contas_ia})"), &mut self.contas, contas_ia > 0)
                .on_hover_text("O login das contas separadas dos perfis. Sem isso, você entra de novo lá.");
        });

        titulo_secao(ui, "Senha do arquivo");
        let precisa = self.precisa_senha();
        ui.columns(2, |c| {
            campo_senha(&mut c[0], if precisa { "Senha (obrigatória)" } else { "Senha (opcional)" }, &mut self.senha, "");
            campo_senha(&mut c[1], "Repita a senha", &mut self.senha2, "");
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(if precisa {
                "Com senhas de banco ou contas de IA, o arquivo inteiro vai cifrado. Sem a senha, ninguém abre; nem você."
            } else {
                "Com senha, o arquivo vai cifrado."
            })
            .color(p.suave)
            .size(12.0),
        );

        titulo_secao(ui, "Onde salvar");
        ui.horizontal(|ui| {
            let largura = ui.available_width() - 110.0;
            ui.vertical(|ui| {
                ui.set_width(largura);
                tema::campo(ui, "Arquivo", &mut self.destino, "");
            });
            ui.vertical(|ui| {
                ui.add_space(18.0);
                if tema::botao_secundario(ui, "Escolher…").clicked() {
                    let atual = std::path::Path::new(&self.destino);
                    let mut dialogo = rfd::FileDialog::new().set_title("Salvar a Colmeia").add_filter("Colmeia", &["colmeia"]);
                    if let Some(pasta) = atual.parent() {
                        dialogo = dialogo.set_directory(pasta);
                    }
                    if let Some(nome) = atual.file_name() {
                        dialogo = dialogo.set_file_name(nome.to_string_lossy());
                    }
                    if let Some(escolhido) = dialogo.save_file() {
                        let mut s = escolhido.to_string_lossy().into_owned();
                        if !s.ends_with(".colmeia") {
                            s.push_str(".colmeia");
                        }
                        self.destino = s;
                    }
                }
            });
        });

        if let Some(e) = &self.erro {
            ui.add_space(10.0);
            ui.label(RichText::new(e).color(p.erro).size(13.0));
        }
        let mut fim = Fim::Continua;
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            if !gerando && tema::botao_secundario(ui, "Cancelar").on_hover_text("Esc").clicked() {
                fim = Fim::Fechar;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if gerando {
                    ui.add(egui::Spinner::new().color(p.destaque));
                    ui.label(RichText::new("Gerando o arquivo…").color(p.suave).size(13.0));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                } else if tema::botao_principal(ui, "Gerar arquivo", !self.perfis.is_empty()).clicked() {
                    self.gerar(&conteudo, ui.ctx());
                }
            });
        });
        fim
    }

    fn gerar(&mut self, conteudo: &api::ConteudoParaLevar, ctx: &egui::Context) {
        self.erro = None;
        let desde = match data_iso(&self.desde) {
            Ok(d) => d,
            Err(e) => {
                self.erro = Some(e);
                return;
            }
        };
        if self.precisa_senha() && self.senha.is_empty() {
            self.erro = Some("Com senhas de banco ou contas de IA, escolha uma senha para o arquivo.".into());
            return;
        }
        if self.senha != self.senha2 {
            self.erro = Some("As duas senhas não são iguais.".into());
            return;
        }
        if !self.destino.starts_with('/') && !self.destino.contains(":\\") {
            self.erro = Some("Escolha onde salvar o arquivo (o caminho completo).".into());
            return;
        }
        let perfis: Vec<i64> = conteudo.perfis.iter().filter(|p| self.perfis.contains(&p.id)).map(|p| p.id).collect();
        let workspaces: Vec<i64> = conteudo
            .perfis
            .iter()
            .filter(|p| self.perfis.contains(&p.id))
            .flat_map(|p| p.workspaces.iter())
            .filter(|w| self.workspaces.contains(&w.id))
            .map(|w| w.id)
            .collect();
        // Nenhum workspace marcado num perfil marcado ainda leva o perfil (com a configuração).
        let workspaces = if workspaces.is_empty() { vec![-1] } else { workspaces };
        let opcoes = serde_json::json!({
            "filtro": {
                "perfis": perfis,
                "workspaces": workspaces,
                "concluidas_desde": desde,
                "fora": self.fora.iter().collect::<Vec<_>>(),
                "bancos": self.bancos,
                "conhecimento": self.conhecimento,
                "rotinas": self.rotinas,
                "comandos": self.comandos,
            },
            "senhas": self.bancos && self.senhas,
            "contas": self.contas,
            "conversas": self.conversas,
            "senha": self.senha,
            "destino": self.destino,
        });
        self.estado = EstadoLevar::Gerando;
        let envio = self.canal.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = envio.send(api::gerar_pacote(opcoes));
            ctx.request_repaint();
        });
    }
}

// ----------------------------------------------------------------- Trazer

enum EstadoTrazer {
    Escolher,
    Lendo,
    Lido(Box<api::LeituraPacote>),
    Trazendo,
    Reiniciando,
}

enum RespostaTrazer {
    Lido(Result<api::LeituraPacote, String>),
    Trazido(Result<api::PacoteTrazido, String>),
}

pub struct Trazer {
    caminho: String,
    senha: String,
    pede_senha: bool,
    pastas: HashMap<i64, String>,
    estado: EstadoTrazer,
    erro: Option<String>,
    aviso: Option<String>,
    canal: (mpsc::Sender<RespostaTrazer>, mpsc::Receiver<RespostaTrazer>),
}

impl Trazer {
    pub fn new() -> Self {
        Trazer {
            caminho: String::new(),
            senha: String::new(),
            pede_senha: false,
            pastas: HashMap::new(),
            estado: EstadoTrazer::Escolher,
            erro: None,
            aviso: None,
            canal: mpsc::channel(),
        }
    }

    #[cfg(test)]
    pub fn de_teste(leitura: api::LeituraPacote) -> Self {
        let mut t = Trazer::new();
        t.caminho = "/home/voce/colmeia-2026-12-15.colmeia".into();
        if let Some(m) = &leitura.manifesto {
            for pr in &m.projetos {
                t.pastas.insert(pr.id, pr.caminho.clone());
            }
        }
        t.estado = EstadoTrazer::Lido(Box::new(leitura));
        t
    }

    fn em_segundo_plano(&self, ctx: &egui::Context, f: impl FnOnce() -> RespostaTrazer + Send + 'static) {
        let envio = self.canal.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = envio.send(f());
            ctx.request_repaint();
        });
    }

    fn receber(&mut self, ctx: &egui::Context) {
        let Ok(r) = self.canal.1.try_recv() else { return };
        match r {
            RespostaTrazer::Lido(Ok(l)) if l.pede_senha => {
                self.pede_senha = true;
                self.estado = EstadoTrazer::Escolher;
                self.erro = Some("Este arquivo tem senha. Digite a senha e abra de novo.".into());
            }
            RespostaTrazer::Lido(Ok(l)) => {
                self.pastas.clear();
                if let Some(m) = &l.manifesto {
                    for pr in &m.projetos {
                        self.pastas.insert(pr.id, pr.caminho.clone());
                    }
                }
                self.estado = EstadoTrazer::Lido(Box::new(l));
            }
            RespostaTrazer::Lido(Err(e)) => {
                self.estado = EstadoTrazer::Escolher;
                self.erro = Some(e);
            }
            RespostaTrazer::Trazido(Ok(t)) => {
                self.estado = EstadoTrazer::Reiniciando;
                self.aviso = (t.senhas > 0).then(|| format!("{} senhas de banco foram para o chaveiro deste computador.", t.senhas));
                reiniciar_depois(ctx);
            }
            RespostaTrazer::Trazido(Err(e)) => {
                self.erro = Some(e);
                if let EstadoTrazer::Trazendo = self.estado {
                    self.estado = EstadoTrazer::Escolher;
                }
            }
        }
    }

    pub fn mostrar(&mut self, ui: &mut egui::Ui) -> Fim {
        let p = cores();
        let ctx = ui.ctx().clone();
        self.receber(&ctx);
        tema::cabecalho(ui, "Trazer de outra Colmeia", "Abre um arquivo .colmeia gerado em \"Levar a Colmeia\" e põe tudo nesta Colmeia.");
        if let EstadoTrazer::Reiniciando = self.estado {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().color(p.destaque));
                ui.label(RichText::new("Pronto. A Colmeia vai fechar e abrir de novo com o que veio.").color(p.texto).size(13.5));
            });
            if let Some(a) = &self.aviso {
                ui.add_space(6.0);
                ui.label(RichText::new(a).color(p.suave).size(12.5));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
            return Fim::Continua;
        }
        let ocupado = matches!(self.estado, EstadoTrazer::Lendo | EstadoTrazer::Trazendo);

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let largura = ui.available_width() - 110.0;
            ui.vertical(|ui| {
                ui.set_width(largura);
                if tema::campo(ui, "Arquivo", &mut self.caminho, "/caminho/colmeia-2026-12-15.colmeia").changed() {
                    self.estado = EstadoTrazer::Escolher;
                }
            });
            ui.vertical(|ui| {
                ui.add_space(18.0);
                if tema::botao_secundario(ui, "Escolher…").clicked()
                    && let Some(a) = rfd::FileDialog::new().set_title("Trazer de outra Colmeia").add_filter("Colmeia", &["colmeia"]).pick_file()
                {
                    self.caminho = a.to_string_lossy().into_owned();
                    self.estado = EstadoTrazer::Escolher;
                    self.erro = None;
                }
            });
        });
        ui.add_space(8.0);
        let mut abrir = false;
        ui.horizontal(|ui| {
            let largura = ui.available_width() - 110.0;
            ui.vertical(|ui| {
                ui.set_width(largura);
                let r = campo_senha(ui, if self.pede_senha { "Senha do arquivo" } else { "Senha do arquivo (se tiver)" }, &mut self.senha, "");
                abrir = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            ui.vertical(|ui| {
                ui.add_space(18.0);
                abrir |= tema::botao_secundario_com(ui, "Abrir", !ocupado && !self.caminho.trim().is_empty()).clicked();
            });
        });
        if abrir && !ocupado && !self.caminho.trim().is_empty() {
            self.erro = None;
            self.estado = EstadoTrazer::Lendo;
            let (caminho, senha) = (self.caminho.trim().to_string(), self.senha.clone());
            self.em_segundo_plano(&ctx, move || RespostaTrazer::Lido(api::ler_pacote(&caminho, &senha)));
        }

        let mut pode_trazer = false;
        if let EstadoTrazer::Lido(l) = &self.estado
            && let Some(m) = &l.manifesto
        {
            titulo_secao(ui, "O que vem");
            let mut partes = vec![format!("{} tarefas", m.tarefas), format!("{} imagens", m.anexos)];
            if m.paginas > 0 {
                partes.push(format!("{} páginas", m.paginas));
            }
            if m.conversas > 0 {
                partes.push(format!("{} conversas", m.conversas));
            }
            if m.senhas > 0 {
                partes.push(format!("{} senhas de banco", m.senhas));
            }
            if m.contas > 0 {
                partes.push(format!("{} contas de IA", m.contas));
            }
            let quando = m.criado_em.get(..10).map(|d| format!("{}/{}/{}", &d[8..10], &d[5..7], &d[..4])).unwrap_or_default();
            ui.label(RichText::new(format!("Perfis {} · {}", m.perfis.join(", "), partes.join(" · "))).color(p.texto).size(13.0));
            ui.label(RichText::new(format!("Gerado em {quando}, na versão {} da Colmeia.", m.versao)).color(p.suave).size(12.0));
            if !m.projetos.is_empty() {
                titulo_secao(ui, "Onde ficam os projetos neste computador");
                egui::ScrollArea::vertical().id_salt("trazer-projetos").max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
                    for pr in &m.projetos {
                        let pasta = self.pastas.entry(pr.id).or_default();
                        let existe = std::path::Path::new(pasta.as_str()).is_dir();
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 4.0, if existe { p.ok } else { p.alerta });
                            ui.label(RichText::new(format!("{} · {}", pr.nome, pr.workspace)).font(tema::forte(13.0)).color(p.texto));
                            ui.label(
                                RichText::new(if existe { "pasta encontrada" } else { "a pasta não existe aqui: clone o repositório nela ou escolha outra" })
                                    .color(p.suave)
                                    .size(12.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            let largura = ui.available_width() - 110.0;
                            ui.vertical(|ui| {
                                ui.set_width(largura);
                                caixa(ui, pasta, "", false);
                            });
                            if tema::botao_secundario(ui, "Escolher…").clicked()
                                && let Some(d) = rfd::FileDialog::new().set_title(format!("Pasta de {}", pr.nome)).pick_folder()
                            {
                                *pasta = d.to_string_lossy().into_owned();
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
            }
            if l.nova {
                pode_trazer = true;
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Trazer troca o que esta Colmeia tem hoje pelo que veio (o banco de agora fica guardado ao lado) e abre a Colmeia de novo.")
                        .color(p.suave)
                        .size(12.5),
                );
            } else {
                ui.add_space(8.0);
                ui.label(RichText::new("Esta Colmeia já tem projetos. Por enquanto, o arquivo só entra numa Colmeia nova.").color(p.alerta).size(13.0));
            }
        }

        if let Some(e) = &self.erro {
            ui.add_space(10.0);
            ui.label(RichText::new(e).color(p.erro).size(13.0));
        }
        let mut fim = Fim::Continua;
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            if !ocupado && tema::botao_secundario(ui, "Cancelar").on_hover_text("Esc").clicked() {
                fim = Fim::Fechar;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ocupado {
                    ui.add(egui::Spinner::new().color(p.destaque));
                    let texto = if matches!(self.estado, EstadoTrazer::Lendo) { "Abrindo o arquivo…" } else { "Trazendo…" };
                    ui.label(RichText::new(texto).color(p.suave).size(13.0));
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                } else if pode_trazer && tema::botao_principal(ui, "Trazer e reabrir", true).clicked() {
                    self.erro = None;
                    self.estado = EstadoTrazer::Trazendo;
                    let (caminho, senha, pastas) = (self.caminho.trim().to_string(), self.senha.clone(), self.pastas.clone());
                    self.em_segundo_plano(&ctx, move || RespostaTrazer::Trazido(api::trazer_pacote(&caminho, &senha, &pastas)));
                }
            });
        });
        fim
    }
}

/// O núcleo desliga sozinho depois de preparar; quando ele sair, a tela abre
/// uma nova (que sobe o núcleo, e ele aplica o que veio) e fecha esta.
fn reiniciar_depois(ctx: &egui::Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let limite = std::time::Instant::now() + std::time::Duration::from_secs(20);
        std::thread::sleep(std::time::Duration::from_millis(800));
        while std::time::Instant::now() < limite && api::perfis().is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if let Ok(eu) = std::env::current_exe() {
            let _ = std::process::Command::new(eu).stdin(std::process::Stdio::null()).spawn();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn data_das_concluidas_vira_iso() {
        assert_eq!(data_iso("").unwrap(), "");
        assert_eq!(data_iso("01/11/2026").unwrap(), "2026-11-01");
        assert!(data_iso("01/11").is_err());
        assert!(data_iso("32/01/2026").is_err());
    }
}
