//! Diálogos: novo projeto, nova tarefa, novo agente e confirmações de remoção. Cada um
//! valida o básico na tela, mas quem decide é o núcleo; a mensagem de erro
//! dele aparece no próprio diálogo.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use eframe::egui::{self, Color32, RichText};

use crate::api;
use crate::dados::{Coluna, Projeto};
use crate::tema::{self, cores};

/// Seletor de pasta nativo, aberto numa thread para a tela não travar.
#[derive(Default)]
pub struct SeletorPasta {
    recebendo: Option<Receiver<Option<PathBuf>>>,
}

impl SeletorPasta {
    pub fn abrir(&mut self) {
        let (envio, recebendo) = mpsc::channel();
        std::thread::spawn(move || {
            let pasta = rfd::FileDialog::new().set_title("Escolha a pasta do projeto").pick_folder();
            let _ = envio.send(pasta);
        });
        self.recebendo = Some(recebendo);
    }

    pub fn aberto(&self) -> bool {
        self.recebendo.is_some()
    }

    /// A pasta escolhida, uma única vez, quando a janela do seletor fecha.
    pub fn resultado(&mut self) -> Option<PathBuf> {
        let recebido = self.recebendo.as_ref()?.try_recv().ok()?;
        self.recebendo = None;
        recebido
    }
}

pub enum Dialogo {
    NovoProjeto(NovoProjeto),
    NovaTarefa(NovaTarefa),
    NovaConversa(NovaConversa),
    NovoAgente(NovoAgente),
    /// `copia`: a tarefa tem cópia isolada, que sai junto. `conversa`: é
    /// uma conversa solta (o texto fala em conversa, não em quadro).
    RemoverTarefa {
        id: i64,
        titulo: String,
        copia: bool,
        conversa: bool,
        erro: Option<String>,
    },
    RemoverProjeto {
        id: i64,
        nome: String,
        erro: Option<String>,
    },
    /// Apagar o workspace inteiro: confirma digitando o nome.
    ApagarWorkspace {
        id: i64,
        nome: String,
        projetos: usize,
        digitado: String,
        erro: Option<String>,
    },
    /// Renomear a tarefa: o título novo vale em todo lugar.
    RenomearTarefa {
        id: i64,
        titulo: String,
        original: String,
        erro: Option<String>,
    },
    /// Levar a tarefa para outro projeto do perfil. Os agentes dela saem
    /// antes (trabalham na pasta de agora); nada muda até confirmar.
    TransferirTarefa(TransferirTarefa),
    /// Primeira captura do perfil: avisa que a imagem guarda o que está visível.
    Captura {
        agente: i64,
        tarefa: i64,
        nao_mostrar: bool,
    },
    /// Fechar a janela com agentes rodando no núcleo.
    Fechar {
        rodando: usize,
        erro: Option<String>,
    },
    /// Você parou um agente rodando: mover a tarefa, excluir ou deixar.
    /// Nada é gravado até a escolha.
    AgenteParado {
        tarefa: i64,
        titulo: String,
        coluna: Coluna,
        copia: bool,
        /// O destino marcado; `None` deixa a tarefa onde está.
        escolha: Option<Coluna>,
        erro: Option<String>,
    },
    /// Escolher o acabamento e o nome da abelha do perfil.
    Mascote(EscolhaMascote),
    /// Ligar o ditado por voz: o tamanho do modelo, o download e o progresso.
    Ditado(AjustesDitado),
    /// Os comandos falados, a voz da abelha e o ouvir o nome.
    Voz(Box<crate::ajustes_voz::AjustesVoz>),
    /// O nome e a imagem de um workspace.
    EditarWorkspace(EditarWorkspace),
    /// A versão nova: o que mudou e atualizar agora ou quando os agentes fecharem.
    Atualizacao(Atualizacao),
    /// O que mudou na versão instalada (do CHANGELOG que vem no programa).
    Novidades(Novidades),
    /// Levar a Colmeia a outro computador (o arquivo .colmeia).
    Levar(Box<crate::levar::Levar>),
    /// Trazer o arquivo de outra Colmeia.
    Trazer(Box<crate::levar::Trazer>),
    /// Apagar o histórico de mensagens de um agente.
    LimparHistorico {
        agente: i64,
        nome: String,
        guardadas: usize,
        erro: Option<String>,
    },
}

pub enum Resultado {
    Continua,
    Fechar,
    /// Algo mudou no núcleo: a tela recarrega projetos e tarefas.
    Mudou,
    ProjetoCriado(i64),
    /// A conversa solta foi criada no projeto: a tela abre o agente nela.
    ConversaCriada {
        tarefa: i64,
        pasta: String,
    },
    /// O agente foi criado e o terminal dele já está rodando no núcleo.
    AgenteCriado(Box<api::Agente>),
    /// Pode capturar (e, se pediu, não mostrar o aviso de novo).
    Capturar {
        agente: i64,
        tarefa: i64,
        nao_mostrar: bool,
    },
    /// "Apagar workspace…" no Editar workspace: passa à confirmação.
    PedirApagarWorkspace(i64),
    /// O workspace saiu; `backup` é onde ficou a cópia do banco.
    WorkspaceApagado {
        id: i64,
        nome: String,
        backup: String,
    },
    /// O histórico de mensagens do agente foi apagado no núcleo.
    HistoricoLimpo(i64),
    /// Excluir a tarefa: passa à confirmação de sempre.
    RemoverTarefa {
        id: i64,
        titulo: String,
        copia: bool,
    },
    /// Fechar só a janela: os agentes seguem no núcleo.
    FecharJanela,
    /// O ditado do perfil ligou ou desligou no núcleo.
    Ditado(bool),
    /// Ligar o ouvir o nome: a abelha fixa abre (é ela que ouve) e a opção liga.
    OuvirNome,
    /// O núcleo já foi encerrado (e os agentes com ele): fechar a janela.
    PararEFechar,
}

pub struct NovoProjeto {
    workspaces: Vec<api::Workspace>,
    workspace: Option<i64>,
    novo_workspace: String,
    pasta: String,
    nome: String,
    seletor: SeletorPasta,
    erro: Option<String>,
}

impl NovoProjeto {
    pub fn new(perfil: i64) -> Self {
        let workspaces = api::workspaces(perfil).unwrap_or_default();
        NovoProjeto {
            workspace: workspaces.first().map(|w| w.id),
            workspaces,
            novo_workspace: String::new(),
            pasta: String::new(),
            nome: String::new(),
            seletor: SeletorPasta::default(),
            erro: None,
        }
    }

    /// Já no workspace dado (o do painel); `None` começa num workspace novo.
    pub fn no_workspace(mut self, workspace: Option<i64>) -> Self {
        self.workspace = match workspace {
            Some(id) if self.workspaces.iter().any(|w| w.id == id) => Some(id),
            Some(_) => self.workspace,
            None => None,
        };
        self
    }
}

/// O que o diálogo de transferir precisa saber da tarefa e do perfil.
pub struct TransferirTarefa {
    pub id: i64,
    pub titulo: String,
    /// O projeto de agora, pelo nome.
    pub projeto: String,
    pub branch: String,
    pub copia: bool,
    /// Os agentes da tarefa, removidos antes de transferir.
    pub agentes: Vec<i64>,
    /// Os outros projetos do perfil, na ordem da barra lateral.
    pub projetos: Vec<Projeto>,
    pub escolha: Option<i64>,
    pub erro: Option<String>,
}

pub struct NovaTarefa {
    projeto: Projeto,
    /// Em "Todos os projetos": os projetos para escolher (vazio quando já há um em foco).
    projetos: Vec<Projeto>,
    branches: Vec<String>,
    /// Branch existente escolhida (ou a da pasta, sem cópia).
    branch: String,
    /// Com cópia isolada: branch nova (com nome e base) ou uma existente.
    copia: bool,
    nova: bool,
    nova_branch: String,
    base: String,
    titulo: String,
    erro: Option<String>,
    /// Foco no título uma vez só, ao abrir.
    focar: bool,
    /// Onde ela entra: o Backlog, ou a coluna do "+" no quadro.
    coluna: Coluna,
}

impl NovaTarefa {
    pub fn new(projeto: Projeto, projetos: Vec<Projeto>) -> Self {
        let branches = if projeto.sem_git { Vec::new() } else { api::branches(projeto.id).unwrap_or_else(|_| vec![projeto.branch_padrao.clone()]) };
        NovaTarefa {
            projetos,
            branch: projeto.branch_padrao.clone(),
            base: projeto.branch_padrao.clone(),
            copia: !projeto.sem_git,
            nova: true,
            nova_branch: String::new(),
            branches,
            projeto,
            titulo: String::new(),
            erro: None,
            focar: true,
            coluna: Coluna::Backlog,
        }
    }

    pub fn na_coluna(mut self, coluna: Coluna) -> Self {
        self.coluna = coluna;
        self
    }
}

/// Uma conversa solta: um agente num projeto, sem tarefa no quadro.
/// Escolhe-se o projeto (a pasta onde o agente trabalha) e, se quiser, um
/// assunto; sem assunto, o título é o dia e a hora.
pub struct NovaConversa {
    projeto: Projeto,
    projetos: Vec<Projeto>,
    assunto: String,
    erro: Option<String>,
    focar: bool,
}

impl NovaConversa {
    pub fn new(projeto: Projeto, projetos: Vec<Projeto>) -> Self {
        NovaConversa { projeto, projetos, assunto: String::new(), erro: None, focar: true }
    }
}

fn nova_conversa(ui: &mut egui::Ui, d: &mut NovaConversa) -> Resultado {
    tema::cabecalho(ui, "Nova conversa", "Uma conversa com o agente, sem tarefa no quadro. Se render trabalho, ela vira tarefa depois.");
    ui.add_space(16.0);
    if !d.projetos.is_empty() {
        rotulo(ui, "Onde o agente trabalha");
        let resposta = tema::chip(ui, "Projeto", &d.projeto.nome, false);
        let mut escolhido = None;
        egui::Popup::menu(&resposta).show(|ui| {
            ui.set_min_width(240.0);
            for p in &d.projetos {
                if tema::opcao_menu(ui, &p.nome, p.id == d.projeto.id) {
                    escolhido = Some(p.clone());
                    ui.close();
                }
            }
        });
        if let Some(p) = escolhido {
            d.projeto = p;
        }
        ui.add_space(12.0);
    }
    let resposta = tema::campo(ui, "Assunto (opcional)", &mut d.assunto, "Ex.: Como escrever a carta para o cliente");
    if std::mem::take(&mut d.focar) {
        resposta.request_focus();
    }
    ui.add_space(6.0);
    dica(ui, &format!("O agente abre em {}, na branch que estiver nela, sem cópia isolada.", d.projeto.caminho));
    mostrar_erro(ui, &d.erro);
    let (cancelar, criar) = rodape(ui, "Começar a conversa", true);
    if cancelar {
        return Resultado::Fechar;
    }
    if !criar {
        return Resultado::Continua;
    }
    // Sem assunto, o título é só "Conversa": a lista mostra a hora ao lado,
    // e o título se muda depois como o de qualquer tarefa.
    let titulo = if d.assunto.trim().is_empty() { "Conversa".to_string() } else { d.assunto.trim().to_string() };
    let pedido = api::NovaTarefa { titulo: &titulo, branch: "", copia: false, nova: false, base: "", tipo: "conversa" };
    match api::criar_tarefa(d.projeto.id, &pedido) {
        Ok(t) => Resultado::ConversaCriada { tarefa: t.id, pasta: d.projeto.caminho.clone() },
        Err(e) => {
            d.erro = Some(e);
            Resultado::Continua
        }
    }
}

/// Ferramenta que pode virar agente: id na API e nome para mostrar.
pub struct Opcao {
    pub id: String,
    pub nome: String,
}

pub struct NovoAgente {
    tarefa: i64,
    pasta: String,
    ferramentas: Vec<Opcao>,
    ferramenta: usize,
    papel: usize,
    conversas: Result<api::Sessoes, String>,
    /// Conversa do Claude Code a retomar; None começa uma nova.
    conversa: Option<usize>,
    erro: Option<String>,
}

pub const PAPEIS: [&str; 4] = ["líder", "dev", "revisor", "testador"];

impl NovoAgente {
    /// `retomar` já deixa escolhida a conversa mais recente do Claude Code na pasta.
    pub fn new(tarefa: i64, pasta: String, ferramentas: Vec<Opcao>, retomar: bool) -> Self {
        let conversas = api::sessoes(tarefa);
        let conversa = if retomar && conversas.as_ref().is_ok_and(|c| !c.sessoes.is_empty()) { Some(0) } else { None };
        let ferramenta = if retomar { ferramentas.iter().position(|f| f.id == "claude").unwrap_or(0) } else { 0 };
        NovoAgente { tarefa, pasta, ferramentas, ferramenta, papel: 1, conversas, conversa, erro: None }
    }
}

impl Dialogo {
    pub fn mostrar(&mut self, ctx: &egui::Context, perfil: i64) -> Resultado {
        let modal = egui::Modal::new(egui::Id::new("dialogo"))
            .frame(tema::moldura_janela())
            .backdrop_color(egui::Color32::from_black_alpha(if tema::claro() { 60 } else { 140 }))
            .show(ctx, |ui| {
                ui.set_width(480.0);
                match self {
                    Dialogo::NovoProjeto(d) => novo_projeto(ui, d, perfil),
                    Dialogo::NovaTarefa(d) => nova_tarefa(ui, d),
                    Dialogo::NovaConversa(d) => nova_conversa(ui, d),
                    Dialogo::NovoAgente(d) => novo_agente(ui, d),
                    Dialogo::RemoverTarefa { id, titulo, conversa: true, erro, .. } => {
                        let texto = format!("\"{titulo}\" sai da lista de conversas e o agente dela é encerrado. Nenhum arquivo é alterado.");
                        confirmar(ui, "Apagar conversa", &texto, erro, || api::remover_tarefa(*id))
                    }
                    Dialogo::RemoverTarefa { id, titulo, copia, erro, .. } => {
                        let texto = if *copia {
                            format!("\"{titulo}\" sai do quadro, os agentes dela são encerrados e a cópia isolada é apagada. A branch continua no repositório.")
                        } else {
                            format!("\"{titulo}\" sai do quadro e os agentes dela são encerrados. Nenhuma branch nem arquivo é alterado.")
                        };
                        confirmar(ui, "Remover tarefa", &texto, erro, || api::remover_tarefa(*id))
                    }
                    Dialogo::RemoverProjeto { id, nome, erro } => confirmar(
                        ui,
                        "Remover projeto da Colmeia",
                        &format!("\"{nome}\" e as tarefas dele saem da Colmeia. A pasta do projeto não é apagada."),
                        erro,
                        || api::remover_projeto(*id),
                    ),
                    Dialogo::ApagarWorkspace { id, nome, projetos, digitado, erro } => apagar_workspace(ui, *id, nome, *projetos, digitado, erro),
                    Dialogo::RenomearTarefa { id, titulo, original, erro } => renomear_tarefa(ui, *id, titulo, original, erro),
                    Dialogo::TransferirTarefa(d) => transferir_tarefa(ui, d),
                    Dialogo::Captura { agente, tarefa, nao_mostrar } => {
                        tema::cabecalho(
                            ui,
                            "Capturar terminal",
                            "A imagem guarda tudo o que está visível, inclusive senhas ou chaves que estiverem na tela. Ela fica só neste computador, anexada à tarefa.",
                        );
                        ui.add_space(14.0);
                        tema::caixa_marcar(ui, "Não mostrar de novo", nao_mostrar);
                        match rodape(ui, "Capturar", true) {
                            (true, _) => Resultado::Fechar,
                            (_, true) => Resultado::Capturar { agente: *agente, tarefa: *tarefa, nao_mostrar: *nao_mostrar },
                            _ => Resultado::Continua,
                        }
                    }
                    Dialogo::Fechar { rodando, erro } => fechar(ui, *rodando, erro),
                    Dialogo::LimparHistorico { agente, nome, guardadas, erro } => limpar_historico(ui, *agente, nome, *guardadas, erro),
                    Dialogo::Mascote(d) => escolher_mascote(ui, d, perfil),
                    Dialogo::Ditado(d) => ajustes_ditado(ui, d, perfil),
                    Dialogo::Voz(d) => crate::ajustes_voz::mostrar(ui, d),
                    Dialogo::EditarWorkspace(d) => editar_workspace(ui, d),
                    Dialogo::Atualizacao(d) => atualizacao(ui, d),
                    Dialogo::Novidades(d) => novidades(ui, d),
                    Dialogo::Levar(d) => {
                        ui.set_width(760.0);
                        match d.mostrar(ui) {
                            crate::levar::Fim::Continua => Resultado::Continua,
                            crate::levar::Fim::Fechar => Resultado::Fechar,
                        }
                    }
                    Dialogo::Trazer(d) => {
                        ui.set_width(760.0);
                        match d.mostrar(ui) {
                            crate::levar::Fim::Continua => Resultado::Continua,
                            crate::levar::Fim::Fechar => Resultado::Fechar,
                        }
                    }
                    Dialogo::AgenteParado { tarefa, titulo, coluna, copia, escolha, erro } => agente_parado(ui, *tarefa, titulo, *coluna, *copia, escolha, erro),
                }
            });
        match modal.inner {
            Resultado::Continua if modal.should_close() => Resultado::Fechar,
            outro => outro,
        }
    }
}

/// A imagem escolhida já volta do núcleo cortada e reduzida (PNG): a prévia
/// mostra exatamente o que vai ficar, e é ela que se grava.
pub struct EditarWorkspace {
    id: i64,
    nome: String,
    original: String,
    atual: Option<egui::TextureHandle>,
    nova: Option<(Vec<u8>, egui::TextureHandle)>,
    tirar: bool,
    preparando: Option<Receiver<Option<PreviaIcone>>>,
    erro: Option<String>,
}

/// A prévia que o núcleo devolve da imagem escolhida: o PNG já cortado.
type PreviaIcone = Result<Vec<u8>, String>;

impl EditarWorkspace {
    pub fn new(id: i64, nome: &str, atual: Option<egui::TextureHandle>) -> Self {
        EditarWorkspace { id, nome: nome.to_string(), original: nome.to_string(), atual, nova: None, tirar: false, preparando: None, erro: None }
    }

    /// Escolher o arquivo e pedir a prévia ao núcleo, numa thread.
    fn escolher(&mut self, ctx: &egui::Context) {
        let (envio, recebendo) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let arquivo = rfd::FileDialog::new().set_title("Imagem do workspace").add_filter("Imagens", &api::FORMATOS_ICONE).pick_file();
            let _ = envio.send(arquivo.map(|a| api::previa_icone(&a)));
            ctx.request_repaint();
        });
        self.preparando = Some(recebendo);
        self.erro = None;
    }
}

/// O nome e a imagem do workspace. A imagem pode ser qualquer foto ou
/// desenho: o meio dela vira o quadrado do trilho.
/// Apagar um workspace: diz o que sai e o que fica, e só libera o botão com
/// o nome digitado (é o que mais se perde de uma vez na Colmeia).
fn apagar_workspace(ui: &mut egui::Ui, id: i64, nome: &str, projetos: usize, digitado: &mut String, erro: &mut Option<String>) -> Resultado {
    let p = cores();
    let quantos = match projetos {
        0 => "Nenhum projeto".to_string(),
        1 => "O projeto".to_string(),
        n => format!("Os {n} projetos"),
    };
    tema::cabecalho(
        ui,
        &format!("Apagar o workspace \"{nome}\""),
        &format!(
            "{quantos} deste workspace, as tarefas, a lousa, a base de conhecimento e as rotinas saem da Colmeia. As pastas no computador não são tocadas, e o histórico, a daily e a sprint continuam mostrando o que foi feito."
        ),
    );
    ui.add_space(10.0);
    ui.label(RichText::new("Antes de apagar, uma cópia do banco fica guardada na pasta de dados da Colmeia.").color(p.suave).size(12.5));
    ui.add_space(14.0);
    tema::campo(ui, &format!("Para confirmar, digite {nome}"), digitado, "o nome do workspace");
    mostrar_erro(ui, erro);
    let confere = digitado.trim() == nome.trim();
    let (mut cancelar, mut apagar) = (false, false);
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        cancelar = tema::botao_secundario(ui, "Cancelar").clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sobre_erro = if tema::claro() { Color32::WHITE } else { p.fundo };
            let texto = RichText::new("Apagar workspace").color(if confere { sobre_erro } else { p.suave }).strong();
            let botao = egui::Button::new(texto)
                .fill(if confere { p.erro } else { p.realce })
                .stroke(egui::Stroke::NONE)
                .corner_radius(egui::CornerRadius::same(tema::RAIO_CONTROLE))
                .min_size(egui::vec2(0.0, 32.0));
            apagar = ui.add_enabled(confere, botao).clicked();
        });
    });
    // Enter não apaga: só o clique, com o nome conferido.
    if cancelar {
        return Resultado::Fechar;
    }
    if !apagar {
        return Resultado::Continua;
    }
    match api::apagar_workspace(id) {
        Ok(r) => Resultado::WorkspaceApagado { id, nome: nome.to_string(), backup: r.backup },
        Err(e) => {
            *erro = Some(e);
            Resultado::Continua
        }
    }
}

fn editar_workspace(ui: &mut egui::Ui, d: &mut EditarWorkspace) -> Resultado {
    let p = cores();
    if let Some(chegou) = d.preparando.as_ref().and_then(|r| r.try_recv().ok()) {
        d.preparando = None;
        match chegou.map(|r| r.and_then(|png| crate::registro::decodificar(&png, None).map(|img| (png, img)))) {
            Some(Ok((png, img))) => {
                let textura = ui.ctx().load_texture(format!("previa-workspace-{}", d.id), img, egui::TextureOptions::LINEAR);
                d.nova = Some((png, textura));
                d.tirar = false;
            }
            Some(Err(e)) => d.erro = Some(e),
            None => {}
        }
    }
    tema::cabecalho(ui, "Editar workspace", "O nome e a imagem aparecem no trilho à esquerda e no topo do painel.");
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(72.0, 72.0), egui::Sense::hover());
        let mostrada = d.nova.as_ref().map(|(_, t)| t.clone()).or(if d.tirar { None } else { d.atual.clone() });
        match &mostrada {
            Some(textura) => crate::lateral::imagem_arredondada(ui, textura, rect, 18),
            None => {
                let nome = if d.nome.trim().is_empty() { &d.original } else { &d.nome };
                let cor = tema::cor_do_nome(nome.trim());
                ui.painter().rect_filled(rect, 18, cor);
                let inicial = nome.trim().chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, inicial, tema::forte(28.0), tema::sobre_destaque());
            }
        }
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let texto = if d.preparando.is_some() { "Preparando…" } else { "Escolher imagem…" };
                if tema::botao_secundario_com(ui, texto, d.preparando.is_none()).clicked() {
                    d.escolher(ui.ctx());
                }
                if mostrada.is_some() && tema::botao_secundario(ui, "Tirar imagem").clicked() {
                    d.nova = None;
                    d.tirar = true;
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("PNG, JPEG, GIF ou WebP. O meio da imagem vira um quadrado.").color(p.suave).size(12.0));
        });
    });
    ui.add_space(14.0);
    tema::campo(ui, "Nome", &mut d.nome, "Ex.: Estudos");
    mostrar_erro(ui, &d.erro);
    ui.add_space(6.0);
    if tema::link_perigo(ui, "Apagar workspace…").clicked() {
        return Resultado::PedirApagarWorkspace(d.id);
    }
    let nome = d.nome.trim().to_string();
    let mudou = nome != d.original || d.nova.is_some() || (d.tirar && d.atual.is_some());
    match rodape(ui, "Salvar", !nome.is_empty() && mudou && d.preparando.is_none()) {
        (true, _) => Resultado::Fechar,
        (_, true) => {
            let mut feito = Ok(());
            if nome != d.original {
                feito = api::renomear_workspace(d.id, &nome).map(|_| ());
                if feito.is_ok() {
                    d.original.clone_from(&nome);
                }
            }
            if feito.is_ok() {
                if let Some((png, _)) = &d.nova {
                    feito = api::trocar_icone(d.id, png).map(|_| ());
                } else if d.tirar && d.atual.is_some() {
                    feito = api::tirar_icone(d.id).map(|_| ());
                }
            }
            match feito {
                Ok(()) => Resultado::Fechar,
                Err(e) => {
                    d.erro = Some(e);
                    Resultado::Continua
                }
            }
        }
        _ => Resultado::Continua,
    }
}

pub struct EscolhaMascote {
    modelo: mascote::Modelo,
    nome: String,
    erro: Option<String>,
}

impl EscolhaMascote {
    pub fn new(modelo: &str, nome: &str) -> Self {
        EscolhaMascote { modelo: mascote::Modelo::do_codigo(modelo), nome: nome.to_string(), erro: None }
    }
}

/// Um instante fixo para as prévias: o diálogo parado não redesenha.
const INSTANTE_DA_PREVIA: mascote::Tempo = mascote::Tempo { total: 1.3, no_estado: 0.6 };

/// O acabamento e o nome da abelha: os cinco modelos lado a lado, os cinco
/// estados do escolhido e o nome, que aparece no resumo, nos balões e na
/// abelha fixa. Grava no perfil; as outras telas recebem pelo evento.
fn escolher_mascote(ui: &mut egui::Ui, d: &mut EscolhaMascote, perfil: i64) -> Resultado {
    tema::cabecalho(ui, "A abelha deste perfil", "A mesma personagem em cinco acabamentos. O nome aparece no resumo, nos balões e na abelha fixa.");
    ui.add_space(16.0);
    let p = cores();
    let (vao, lado) = (6.0, (ui.available_width() - 4.0 * 6.0) / 5.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = vao;
        for modelo in mascote::Modelo::TODOS {
            let (rect, resposta) = ui.allocate_exact_size(egui::vec2(lado, lado + 18.0), egui::Sense::click());
            let escolhido = modelo == d.modelo;
            if escolhido {
                ui.painter().rect_filled(rect, 12, tema::fundo_escolhido());
                ui.painter().rect_stroke(rect, 12, egui::Stroke::new(1.5, p.destaque), egui::StrokeKind::Inside);
            } else {
                tema::fundo_ao_passar(ui, &resposta, rect, 12, true);
            }
            let caixa = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 4.0), egui::vec2(lado, lado)).shrink(10.0);
            mascote::desenhar(&ui.painter_at(rect), caixa.center(), caixa.height(), modelo, mascote::Estado::Trabalhando, INSTANTE_DA_PREVIA);
            let cor = if escolhido { p.texto } else { p.suave };
            ui.painter().text(
                egui::pos2(rect.center().x, rect.bottom() - 12.0),
                egui::Align2::CENTER_CENTER,
                modelo.nome(),
                egui::FontId::proportional(11.5),
                cor,
            );
            if resposta.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                d.modelo = modelo;
            }
        }
    });
    ui.add_space(14.0);
    rotulo(ui, "Os estados");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = vao;
        for estado in mascote::Estado::TODOS {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(lado, lado * 0.8 + 16.0), egui::Sense::hover());
            let caixa = egui::Rect::from_min_size(rect.min, egui::vec2(lado, lado * 0.8)).shrink(8.0);
            mascote::desenhar(&ui.painter_at(rect), caixa.center(), caixa.height(), d.modelo, estado, INSTANTE_DA_PREVIA);
            ui.painter().text(
                egui::pos2(rect.center().x, rect.bottom() - 8.0),
                egui::Align2::CENTER_CENTER,
                estado.nome(),
                egui::FontId::proportional(11.0),
                p.suave,
            );
        }
    });
    ui.add_space(14.0);
    tema::campo(ui, "Nome", &mut d.nome, api::NOME_DA_ABELHA);
    mostrar_erro(ui, &d.erro);
    let nome = d.nome.trim();
    match rodape(ui, "Salvar", !nome.is_empty()) {
        (true, _) => Resultado::Fechar,
        (_, true) => match api::definir_mascote(perfil, d.modelo.codigo(), nome) {
            Ok(()) => Resultado::Fechar,
            Err(e) => {
                d.erro = Some(format!("Não consegui salvar a abelha: {e}"));
                Resultado::Continua
            }
        },
        _ => Resultado::Continua,
    }
}

pub struct AjustesDitado {
    /// O base e o small (o estado vem do núcleo ao abrir; depois, pelos eventos).
    pub modelos: crate::ajustes_voz::ModeloWhisper,
    pub ligado: bool,
    erro: Option<String>,
}

impl AjustesDitado {
    pub fn new(ligado: bool, preferido: &str) -> Self {
        let (modelos, erro) = crate::ajustes_voz::ModeloWhisper::novo(preferido);
        AjustesDitado { modelos, ligado, erro }
    }
}

/// "148 MB", como os gerenciadores de arquivos mostram.
pub fn megabytes(bytes: i64) -> String {
    format!("{} MB", (bytes as f64 / 1_000_000.0).round() as i64)
}

/// O ditado por voz: o que ele faz, o tamanho do modelo antes de baixar, o
/// progresso com Cancelar e, com o modelo no computador, ligar, desligar e apagar.
fn ajustes_ditado(ui: &mut egui::Ui, d: &mut AjustesDitado, perfil: i64) -> Resultado {
    tema::cabecalho(
        ui,
        "Ditado por voz",
        "Fale em vez de digitar na caixa de mensagem das tarefas. O texto aparece na caixa para você revisar e nunca é enviado sozinho. A transcrição roda neste computador, sem internet e sem tokens, e o áudio não é gravado.",
    );
    ui.add_space(14.0);
    let p = cores();
    let tamanho = megabytes(d.modelos.base.tamanho.max(1));
    let pronto = d.modelos.pronto();
    let baixando = !pronto && d.modelos.base.estado == "baixando";
    let texto = match (d.ligado, pronto, baixando) {
        (true, true, _) => format!("Ligado. Clique no microfone da caixa de mensagem ou segure {} enquanto fala.", crate::voz::ATALHO),
        (_, _, true) => "Baixando o modelo. Pode fechar esta janela: o ditado liga sozinho quando o download terminar.".to_string(),
        (_, true, _) => "O modelo de voz já está neste computador.".to_string(),
        _ => format!(
            "Para ligar, a Colmeia baixa uma vez o modelo de voz Whisper base (multilíngue), com {tamanho}, do repositório oficial do whisper.cpp, e confere o arquivo antes de usar. Depois disso, o ditado funciona sem internet."
        ),
    };
    ui.label(RichText::new(texto).color(p.texto).size(13.0));
    if baixando {
        ui.add_space(12.0);
        let fracao = d.modelos.base.baixados as f32 / d.modelos.base.tamanho.max(1) as f32;
        ui.add(egui::ProgressBar::new(fracao).fill(p.destaque).desired_height(8.0));
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{} de {tamanho}", megabytes(d.modelos.base.baixados))).color(p.suave).size(12.0));
    }
    if d.modelos.base.estado == "erro" && !d.modelos.base.erro.is_empty() {
        ui.add_space(10.0);
        ui.label(RichText::new(&d.modelos.base.erro).color(p.erro).size(12.5));
    }
    if pronto && let Some(e) = d.modelos.mostrar(ui, perfil) {
        d.erro = Some(e);
    }
    mostrar_erro(ui, &d.erro);

    let (mut fechar, mut acao, mut apagar) = (false, false, false);
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        fechar = tema::botao_secundario(ui, if baixando || d.ligado { "Fechar" } else { "Cancelar" }).clicked();
        if d.modelos.base.estado == "pronto" {
            apagar = tema::botao_secundario(ui, &format!("Apagar o base ({tamanho})"))
                .on_hover_text("Libera o espaço; o ditado desliga em todos os perfis.")
                .clicked();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let rotulo = match (d.ligado && pronto, pronto, baixando) {
                (true, _, _) => "Desligar".to_string(),
                (_, _, true) => "Cancelar download".to_string(),
                (_, true, _) => "Ligar".to_string(),
                _ => format!("Baixar {tamanho} e ligar"),
            };
            acao = if d.ligado && pronto || baixando { tema::botao_alerta(ui, &rotulo).clicked() } else { tema::botao_principal(ui, &rotulo, true).clicked() };
        });
    });
    if fechar {
        return Resultado::Fechar;
    }
    let falhou = |d: &mut AjustesDitado, o_que: &str, e: String| {
        d.erro = Some(format!("Não consegui {o_que}: {e}"));
        Resultado::Continua
    };
    if apagar {
        return match api::remover_voz() {
            Ok(m) => {
                d.modelos.base = m;
                // Com o small no disco, o ditado continua ligado.
                let estava = d.ligado && !d.modelos.pronto();
                if estava {
                    d.ligado = false;
                    Resultado::Ditado(false)
                } else {
                    Resultado::Continua
                }
            }
            Err(e) => falhou(d, "apagar o modelo", e),
        };
    }
    if !acao {
        return Resultado::Continua;
    }
    d.erro = None;
    match (d.ligado && pronto, pronto, baixando) {
        (true, _, _) | (_, true, _) => {
            let ligar = !d.ligado;
            match api::definir_ditado(perfil, ligar) {
                Ok(()) => Resultado::Ditado(ligar),
                Err(e) => falhou(d, if ligar { "ligar o ditado" } else { "desligar o ditado" }, e),
            }
        }
        (_, _, true) => match api::cancelar_voz() {
            Ok(()) => Resultado::Continua,
            Err(e) => falhou(d, "cancelar o download", e),
        },
        _ => match api::baixar_voz(perfil) {
            Ok(m) => {
                d.modelos.base = m;
                Resultado::Continua
            }
            Err(e) => falhou(d, "começar o download", e),
        },
    }
}

/// Renomear a tarefa. Enter salva; o título novo vale no quadro, na daily,
/// na sprint e no histórico (a branch e a pasta não mudam).
fn renomear_tarefa(ui: &mut egui::Ui, id: i64, titulo: &mut String, original: &str, erro: &mut Option<String>) -> Resultado {
    tema::cabecalho(ui, "Renomear tarefa", "O título novo vale no quadro, na daily, na sprint e no histórico. A branch e a pasta não mudam.");
    ui.add_space(14.0);
    let campo = tema::campo(ui, "Título", titulo, "");
    if ui.memory(|m| m.focused().is_none()) {
        campo.request_focus();
    }
    mostrar_erro(ui, erro);
    let novo = titulo.trim().to_string();
    let habilitado = !novo.is_empty() && novo != original.trim() && novo.chars().count() <= 200;
    let (cancelar, mut confirmar) = rodape(ui, "Salvar", habilitado);
    confirmar |= habilitado && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if cancelar {
        return Resultado::Fechar;
    }
    if confirmar {
        match api::renomear_tarefa(id, &novo) {
            Ok(_) => return Resultado::Mudou,
            Err(e) => *erro = Some(e),
        }
    }
    Resultado::Continua
}

/// Transferir a tarefa para outro projeto. As opções são os outros projetos
/// do perfil, com o workspace de cada um; a cópia isolada impede (ela é do
/// repositório de agora) e os agentes saem antes, avisado aqui.
fn transferir_tarefa(ui: &mut egui::Ui, d: &mut TransferirTarefa) -> Resultado {
    tema::cabecalho(ui, "Transferir tarefa", &format!("\"{}\" sai de {} com as notas, a lousa, os anexos e o histórico.", d.titulo, d.projeto));
    mostrar_erro(ui, &d.erro);
    ui.add_space(18.0);
    if d.projetos.is_empty() {
        dica(ui, "Não há outro projeto neste perfil. Adicione o projeto de destino na barra lateral antes.");
    }
    ui.spacing_mut().item_spacing.y = 8.0;
    let cor = cores().destaque;
    for p in &d.projetos {
        let consequencia = if p.sem_git { format!("{} · pasta sem git", p.workspace) } else { p.workspace.clone() };
        if opcao_destino(ui, &p.nome, &consequencia, cor, d.escolha == Some(p.id)) {
            d.escolha = Some(p.id);
        }
    }
    ui.add_space(12.0);
    if d.copia {
        dica(ui, "Uma tarefa com cópia isolada não muda de projeto: a cópia é do repositório de agora.");
    } else {
        match d.agentes.len() {
            0 => {}
            1 => dica(ui, "O agente da tarefa é parado e removido antes: ele trabalha na pasta do projeto de agora."),
            n => dica(ui, &format!("Os {n} agentes da tarefa são parados e removidos antes: eles trabalham na pasta do projeto de agora.")),
        }
        if !d.branch.is_empty() {
            dica(ui, &format!("A branch {} só segue se existir no outro repositório; senão a tarefa fica sem branch.", d.branch));
        }
    }
    let habilitado = d.escolha.is_some() && !d.copia;
    let (cancelar, confirmar) = rodape(ui, "Transferir", habilitado);
    if cancelar {
        return Resultado::Fechar;
    }
    if !confirmar {
        return Resultado::Continua;
    }
    let Some(projeto) = d.escolha else { return Resultado::Continua };
    for agente in &d.agentes {
        if let Err(e) = api::remover_agente(*agente) {
            d.erro = Some(format!("Não consegui remover o agente: {e}"));
            return Resultado::Continua;
        }
    }
    d.agentes.clear();
    match api::transferir_tarefa(d.id, projeto) {
        Ok(_) => Resultado::Mudou,
        Err(e) => {
            d.erro = Some(format!("Não consegui transferir: {e}"));
            Resultado::Continua
        }
    }
}

fn mostrar_erro(ui: &mut egui::Ui, erro: &Option<String>) {
    if let Some(e) = erro {
        ui.add_space(10.0);
        ui.label(RichText::new(e).color(cores().erro).size(12.5));
    }
}

/// Linha de botões do rodapé: Cancelar à esquerda, a ação à direita. Em todos
/// os diálogos Enter confirma (se a ação estiver habilitada) e Esc cancela.
fn rodape(ui: &mut egui::Ui, acao: &str, habilitado: bool) -> (bool, bool) {
    let (mut cancelar, mut confirmar) = (false, false);
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        cancelar = tema::botao_secundario(ui, "Cancelar").clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            confirmar = tema::botao_principal(ui, acao, habilitado).clicked();
        });
    });
    confirmar |= habilitado && ui.input(|i| i.key_pressed(egui::Key::Enter));
    (cancelar, confirmar)
}

/// Fechar a janela com agentes rodando: eles continuam no núcleo e gastam a conta de IA.
fn fechar(ui: &mut egui::Ui, rodando: usize, erro: &mut Option<String>) -> Resultado {
    let titulo = if rodando == 1 { "1 agente continua rodando".to_string() } else { format!("{rodando} agentes continuam rodando") };
    tema::cabecalho(
        ui,
        &titulo,
        "Fechar a janela não para os agentes: eles seguem no núcleo e usam a conta de IA. Para parar todos, o núcleo é encerrado e cada agente tem uns segundos para salvar a conversa.",
    );
    mostrar_erro(ui, erro);
    let (mut cancelar, mut parar, mut fechar) = (false, false, false);
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        cancelar = tema::botao_secundario(ui, "Cancelar").on_hover_text("Esc").clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            fechar = tema::botao_principal(ui, "Fechar a janela", true).clicked();
            ui.add_space(8.0);
            // A ação que encerra os agentes, no estilo de alerta.
            parar = tema::botao_alerta(ui, "Parar todos e fechar").clicked();
        });
    });
    if cancelar {
        return Resultado::Fechar;
    }
    if fechar || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        return Resultado::FecharJanela;
    }
    if parar {
        return match api::encerrar_nucleo() {
            Ok(()) => Resultado::PararEFechar,
            Err(e) => {
                *erro = Some(format!("Não consegui encerrar o núcleo: {e}"));
                Resultado::Continua
            }
        };
    }
    Resultado::Continua
}

pub struct Atualizacao {
    pub estado: api::EstadoAtualizacao,
    erro: Option<String>,
}

impl Atualizacao {
    pub fn new(estado: api::EstadoAtualizacao) -> Self {
        Atualizacao { estado, erro: None }
    }
}

/// A versão deste programa.
pub const VERSAO: &str = env!("CARGO_PKG_VERSION");

/// O CHANGELOG vai dentro do programa: "Ver o que mudou" funciona sem rede.
const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

pub struct Novidades {
    versao: String,
    notas: String,
}

impl Novidades {
    pub fn da_versao_instalada() -> Self {
        Novidades { versao: VERSAO.to_string(), notas: notas_da_versao(CHANGELOG, VERSAO) }
    }

    #[cfg(test)]
    pub fn de_teste(versao: &str, notas: &str) -> Self {
        Novidades { versao: versao.into(), notas: notas.into() }
    }
}

/// A seção de uma versão no CHANGELOG ("## [0.5.0] · data"), sem o título,
/// até a próxima versão. Sem a seção, vazio.
fn notas_da_versao(changelog: &str, versao: &str) -> String {
    let titulo = format!("## [{versao}]");
    let mut linhas = changelog.lines().skip_while(|l| !l.starts_with(&titulo));
    if linhas.next().is_none() {
        return String::new();
    }
    linhas.take_while(|l| !l.starts_with("## ")).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// O que mudou na versão instalada, com as mesmas notas da janela de atualizar.
fn novidades(ui: &mut egui::Ui, d: &mut Novidades) -> Resultado {
    let p = cores();
    tema::cabecalho(ui, &format!("O que mudou na {}", d.versao), "A versão que você usa agora.");
    ui.add_space(12.0);
    egui::Frame::new().fill(tema::misturar(p.superficie, p.texto, 0.04)).corner_radius(10).inner_margin(14).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
            if d.notas.is_empty() {
                ui.label(RichText::new("As notas desta versão não vieram no programa.").color(p.suave).size(12.5));
            } else {
                mostrar_notas(ui, &d.notas);
            }
        });
    });
    ui.add_space(20.0);
    let mut fechar = false;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        fechar = tema::botao_dialogo(ui, "Fechar", tema::EstiloBotao::Principal).on_hover_text("Esc").clicked();
    });
    if fechar { Resultado::Fechar } else { Resultado::Continua }
}

/// Um pedaço das notas do CHANGELOG: o título da seção, um item ou um parágrafo.
#[derive(Debug, PartialEq)]
enum Bloco {
    Titulo(String),
    Item(String),
    Texto(String),
}

/// As notas em blocos; a linha recuada continua o item de cima.
fn blocos_das_notas(notas: &str) -> Vec<Bloco> {
    let mut blocos = Vec::new();
    for linha in notas.lines() {
        let limpa = linha.trim();
        if limpa.is_empty() {
            continue;
        }
        if let Some(titulo) = limpa.strip_prefix("### ") {
            blocos.push(Bloco::Titulo(titulo.to_string()));
        } else if let Some(item) = limpa.strip_prefix("- ") {
            blocos.push(Bloco::Item(item.to_string()));
        } else if linha.starts_with(' ')
            && let Some(Bloco::Item(item)) = blocos.last_mut()
        {
            item.push(' ');
            item.push_str(limpa);
        } else {
            blocos.push(Bloco::Texto(limpa.to_string()));
        }
    }
    blocos
}

/// As notas com o título da seção em negrito e cada item com o ponto
/// pendurado: a segunda linha começa embaixo do texto, não do ponto.
fn mostrar_notas(ui: &mut egui::Ui, notas: &str) {
    let p = cores();
    let largura = ui.available_width();
    for (i, bloco) in blocos_das_notas(notas).iter().enumerate() {
        match bloco {
            Bloco::Titulo(t) => {
                if i > 0 {
                    ui.add_space(10.0);
                }
                ui.label(RichText::new(t).font(tema::forte(13.5)).color(p.texto));
                ui.add_space(4.0);
            }
            Bloco::Item(t) => {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // O ponto no meio da primeira linha do texto.
                    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::hover());
                    ui.painter().circle_filled(egui::pos2(r.left() + 5.0, r.top() + 9.0), 2.0, p.suave);
                    // Na linha, o rótulo não quebra sozinho: o wrap usa o que sobra ao lado do ponto.
                    ui.add(egui::Label::new(crate::conhecimento::texto_da_nota(t, largura - 16.0, None)).wrap());
                });
                ui.add_space(3.0);
            }
            Bloco::Texto(t) => {
                ui.label(crate::conhecimento::texto_da_nota(t, largura, None));
                ui.add_space(3.0);
            }
        }
    }
}

/// A versão nova: o que mudou, rolando, e embaixo o que dá para fazer agora.
/// Atualizar reinicia a Colmeia; com agentes rodando, dá para esperar eles fecharem.
fn atualizacao(ui: &mut egui::Ui, d: &mut Atualizacao) -> Resultado {
    let p = cores();
    let e = &d.estado;
    tema::cabecalho(ui, &format!("Versão {} disponível", e.versao), &format!("Você está na {}. Veja o que mudou.", e.atual));
    ui.add_space(12.0);
    egui::Frame::new().fill(tema::misturar(p.superficie, p.texto, 0.04)).corner_radius(10).inner_margin(14).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| mostrar_notas(ui, &e.notas));
    });
    ui.add_space(14.0);
    let abertos = e.abertos;
    let fecha = match abertos {
        0 => String::new(),
        1 => " e fecha 1 agente que está rodando".to_string(),
        n => format!(" e fecha {n} agentes que estão rodando"),
    };
    let (texto, cor) = match e.estado.as_str() {
        "baixando" => {
            let fracao = e.baixados as f32 / e.tamanho.max(1) as f32;
            ui.add(egui::ProgressBar::new(fracao).fill(p.destaque).desired_height(8.0));
            ui.add_space(4.0);
            (format!("Baixando {} de {}", megabytes(e.baixados), megabytes(e.tamanho)), p.suave)
        }
        "pronta" if e.ao_fechar => ("A versão nova já está pronta e entra sozinha quando os agentes fecharem.".to_string(), p.suave),
        "reiniciando" => ("Reiniciando a Colmeia…".to_string(), p.suave),
        "erro" => (e.erro.clone(), p.erro),
        _ if !e.instalavel => ("Esta instalação não se atualiza sozinha. Baixe a versão nova pela página dela.".to_string(), p.suave),
        _ => (
            format!("Atualizar reinicia a Colmeia{fecha}. Antes, a Colmeia guarda uma cópia da versão de agora e volta para ela se a nova não abrir."),
            p.suave,
        ),
    };
    if !texto.is_empty() {
        ui.label(RichText::new(texto).color(cor).size(12.5));
    }
    mostrar_erro(ui, &d.erro);

    #[derive(PartialEq)]
    enum Escolha {
        Nada,
        Depois,
        Agora,
        AoFechar,
        Cancelar,
        Pagina,
    }
    let mut escolha = Escolha::Nada;
    ui.add_space(20.0);
    use tema::EstiloBotao::{Discreto, Perigo, Principal, Secundario};
    ui.horizontal(|ui| {
        let ocupada = matches!(e.estado.as_str(), "baixando" | "reiniciando") || (e.estado == "pronta" && e.ao_fechar);
        if ocupada {
            if e.estado != "reiniciando" && tema::botao_dialogo(ui, "Cancelar", Secundario).clicked() {
                escolha = Escolha::Cancelar;
            }
        } else if tema::botao_dialogo(ui, "Depois", Discreto).on_hover_text("Esc").clicked() {
            escolha = Escolha::Depois;
        }
        // Da direita para a esquerda: o caminho recomendado fica na ponta.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if e.estado == "reiniciando" || e.estado == "baixando" {
                return;
            }
            if !e.instalavel {
                if tema::botao_dialogo(ui, "Abrir a página", Principal).clicked() {
                    escolha = Escolha::Pagina;
                }
                return;
            }
            if abertos == 0 || e.ao_fechar {
                if tema::botao_dialogo(ui, "Atualizar agora", if abertos == 0 { Principal } else { Perigo }).clicked() {
                    escolha = Escolha::Agora;
                }
                return;
            }
            // Com agentes rodando, esperar eles fecharem é o recomendado;
            // atualizar agora fecha os agentes, em vermelho.
            if tema::botao_dialogo(ui, "Quando os agentes fecharem", Principal).clicked() {
                escolha = Escolha::AoFechar;
            }
            if tema::botao_dialogo(ui, "Atualizar agora", Perigo).clicked() {
                escolha = Escolha::Agora;
            }
        });
    });
    let resultado = match escolha {
        Escolha::Nada => return Resultado::Continua,
        Escolha::Depois => return Resultado::Fechar,
        Escolha::Pagina => crate::sistema::abrir_link(&e.pagina).map(|_| Resultado::Fechar),
        Escolha::Agora => api::instalar_atualizacao("agora").map(|_| Resultado::Continua),
        Escolha::AoFechar => api::instalar_atualizacao("ao_fechar").map(|_| Resultado::Fechar),
        Escolha::Cancelar => api::cancelar_atualizacao().map(|_| Resultado::Continua),
    };
    resultado.unwrap_or_else(|erro| {
        d.erro = Some(format!("Não consegui: {erro}"));
        Resultado::Continua
    })
}

/// Apagar as mensagens guardadas de um agente (a seta para cima deixa de trazê-las).
fn limpar_historico(ui: &mut egui::Ui, agente: i64, nome: &str, guardadas: usize, erro: &mut Option<String>) -> Resultado {
    let texto =
        if guardadas == 1 { format!("Apagar a mensagem guardada de «{nome}»?") } else { format!("Apagar as {guardadas} mensagens guardadas de «{nome}»?") };
    tema::cabecalho(ui, "Limpar histórico", &texto);
    mostrar_erro(ui, erro);
    let (mut cancelar, mut apagar) = (false, false);
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        cancelar = tema::botao_secundario(ui, "Cancelar").on_hover_text("Esc").clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            apagar = tema::botao_alerta(ui, "Apagar").clicked();
        });
    });
    if cancelar {
        return Resultado::Fechar;
    }
    if apagar {
        return match api::limpar_mensagens(agente) {
            Ok(()) => Resultado::HistoricoLimpo(agente),
            Err(e) => {
                *erro = Some(format!("Não consegui apagar: {e}"));
                Resultado::Continua
            }
        };
    }
    Resultado::Continua
}

/// Uma opção da caixa "O agente parou": a marca redonda, o ponto na cor da
/// coluna, o nome e a consequência embaixo. O clique marca; devolve se marcou.
fn opcao_destino(ui: &mut egui::Ui, nome: &str, consequencia: &str, cor: Color32, marcada: bool) -> bool {
    let p = cores();
    let largura = ui.available_width();
    let fonte_nome = tema::forte(14.0);
    let fonte_sub = egui::FontId::proportional(12.5);
    let texto_largura = largura - 12.0 - 16.0 - 12.0 - 12.0;
    let g_nome = ui.painter().layout(nome.to_string(), fonte_nome, p.texto, texto_largura - 16.0);
    let g_sub = ui.painter().layout(consequencia.to_string(), fonte_sub, p.suave, texto_largura);
    let altura = 10.0 + g_nome.size().y + 3.0 + g_sub.size().y + 10.0;
    let (rect, resposta) = ui.allocate_exact_size(egui::vec2(largura, altura), egui::Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    let pintor = ui.painter();
    let borda = if marcada {
        p.destaque
    } else if resposta.hovered() {
        p.suave
    } else {
        p.borda
    };
    let fundo = if marcada {
        p.destaque.gamma_multiply(0.08)
    } else if resposta.hovered() {
        p.realce
    } else {
        Color32::TRANSPARENT
    };
    pintor.rect(rect, egui::CornerRadius::same(tema::RAIO_CARTAO), fundo, egui::Stroke::new(1.0, borda), egui::StrokeKind::Inside);
    let centro = egui::pos2(rect.left() + 12.0 + 8.0, rect.top() + 10.0 + g_nome.size().y / 2.0);
    pintor.circle_stroke(centro, 7.0, egui::Stroke::new(1.5, if marcada { p.destaque } else { p.suave }));
    if marcada {
        pintor.circle_filled(centro, 3.8, p.destaque);
    }
    let x = rect.left() + 12.0 + 16.0 + 12.0;
    pintor.circle_filled(egui::pos2(x + 4.0, centro.y), 4.0, cor);
    pintor.galley(egui::pos2(x + 16.0, rect.top() + 10.0), g_nome.clone(), p.texto);
    pintor.galley(egui::pos2(x, rect.top() + 10.0 + g_nome.size().y + 3.0), g_sub, p.suave);
    resposta.clicked()
}

/// Depois de parar um agente pela tela: o que fazer com a tarefa, como uma
/// escolha explicada (uma opção por linha, a consequência embaixo) e um
/// Confirmar só. Deixar onde está vem marcado; Esc e Cancelar não mudam
/// nada. "Agente trabalhando" não entra: sem agente, a tarefa não vai para
/// lá (ela vai sozinha quando você chamar outro).
fn agente_parado(
    ui: &mut egui::Ui,
    tarefa: i64,
    titulo: &str,
    coluna: Coluna,
    copia: bool,
    escolha: &mut Option<Coluna>,
    erro: &mut Option<String>,
) -> Resultado {
    tema::cabecalho(ui, "O agente parou. E a tarefa?", &format!("\"{titulo}\" está em {}. Escolha para onde ela vai; nada muda até confirmar.", coluna.nome()));
    mostrar_erro(ui, erro);
    ui.add_space(18.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    let ficar = format!("Deixar em {}", coluna.nome());
    if opcao_destino(ui, &ficar, "Vou chamar outro agente ou continuar depois.", crate::quadro::cor_da_coluna(coluna), escolha.is_none()) {
        *escolha = None;
    }
    let destinos: [(Coluna, &str, &str); 3] = [
        (Coluna::Revisao, "Enviar para revisão", "O trabalho ficou pronto e alguém vai conferir."),
        (Coluna::Concluido, "Concluir", "Terminou e não precisa de revisão. Entra na daily de hoje como concluída."),
        (Coluna::Backlog, "Voltar ao backlog", "Não vai andar agora; fica na fila sem agente."),
    ];
    for (c, nome, consequencia) in destinos {
        if c == coluna {
            continue;
        }
        if opcao_destino(ui, nome, consequencia, crate::quadro::cor_da_coluna(c), *escolha == Some(c)) {
            *escolha = Some(c);
        }
    }
    let (mut cancelar, mut confirmar, mut excluir) = (false, false, false);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        excluir = tema::link_perigo(ui, "Excluir tarefa…").on_hover_text("A tarefa sai do quadro; pede confirmação").clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            confirmar = tema::botao_dialogo(ui, "Confirmar", tema::EstiloBotao::Principal).on_hover_text("Enter").clicked();
            ui.add_space(6.0);
            cancelar = tema::botao_dialogo(ui, "Cancelar", tema::EstiloBotao::Secundario).on_hover_text("Esc").clicked();
        });
    });
    confirmar |= ui.input(|i| i.key_pressed(egui::Key::Enter));
    if cancelar {
        return Resultado::Fechar;
    }
    if excluir {
        return Resultado::RemoverTarefa { id: tarefa, titulo: titulo.to_string(), copia };
    }
    if !confirmar {
        return Resultado::Continua;
    }
    match escolha.map(|c| api::mover_tarefa(tarefa, c.chave())) {
        None => Resultado::Fechar,
        Some(Ok(_)) => Resultado::Mudou,
        Some(Err(e)) => {
            *erro = Some(format!("Não consegui mover a tarefa: {e}"));
            Resultado::Continua
        }
    }
}

fn novo_projeto(ui: &mut egui::Ui, d: &mut NovoProjeto, perfil: i64) -> Resultado {
    tema::cabecalho(
        ui,
        "Novo projeto",
        "Aponte para um repositório git ou para qualquer pasta de trabalho (sem git, ela entra sem branches). A Colmeia não altera nada ao adicionar.",
    );
    ui.add_space(16.0);

    // Workspace: um dos existentes ou um novo.
    let atual = d.workspaces.iter().find(|w| Some(w.id) == d.workspace).map(|w| w.nome.clone()).unwrap_or_else(|| "novo".into());
    let resposta = tema::chip(ui, "Workspace", &atual, false);
    egui::Popup::menu(&resposta).show(|ui| {
        ui.set_min_width(240.0);
        for w in &d.workspaces {
            if tema::opcao_menu(ui, &w.nome, Some(w.id) == d.workspace) {
                d.workspace = Some(w.id);
                ui.close();
            }
        }
        if tema::opcao_menu(ui, "+ Novo workspace", d.workspace.is_none()) {
            d.workspace = None;
            ui.close();
        }
    });
    if d.workspace.is_none() {
        ui.add_space(10.0);
        tema::campo(ui, "Nome do novo workspace", &mut d.novo_workspace, "Ex.: Empresa X");
    }
    ui.add_space(12.0);

    if let Some(pasta) = d.seletor.resultado() {
        d.pasta = pasta.display().to_string();
    }
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 150.0);
            tema::campo(ui, "Pasta do projeto", &mut d.pasta, "/home/voce/projetos/meu-projeto");
        });
        ui.vertical(|ui| {
            ui.add_space(20.0);
            let rotulo = if d.seletor.aberto() { "Escolhendo…" } else { "Escolher pasta…" };
            if tema::botao_secundario(ui, rotulo).clicked() && !d.seletor.aberto() {
                d.seletor.abrir();
            }
        });
    });
    ui.add_space(12.0);
    let sugestao = std::path::Path::new(d.pasta.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    tema::campo_mascarado(ui, "Nome do projeto", &mut d.nome, if sugestao.is_empty() { "Ex.: loja-web" } else { &sugestao }, crate::mascara::Mascara::Nome);
    mostrar_erro(ui, &d.erro);

    let pronto = !d.pasta.trim().is_empty() && (d.workspace.is_some() || !d.novo_workspace.trim().is_empty());
    let (cancelar, criar) = rodape(ui, "Adicionar projeto", pronto);
    if cancelar {
        return Resultado::Fechar;
    }
    if !criar {
        return Resultado::Continua;
    }
    let workspace = match d.workspace {
        Some(id) => id,
        None => match api::criar_workspace(perfil, d.novo_workspace.trim()) {
            Ok(w) => {
                d.workspaces.push(w.clone());
                d.workspace = Some(w.id);
                w.id
            }
            Err(e) => {
                d.erro = Some(format!("Workspace: {e}"));
                return Resultado::Continua;
            }
        },
    };
    let nome = if d.nome.trim().is_empty() { sugestao } else { d.nome.trim().to_string() };
    match api::criar_projeto(workspace, &nome, d.pasta.trim()) {
        Ok(p) => Resultado::ProjetoCriado(p.id),
        Err(e) => {
            d.erro = Some(e);
            Resultado::Continua
        }
    }
}

fn nova_tarefa(ui: &mut egui::Ui, d: &mut NovaTarefa) -> Resultado {
    tema::cabecalho(ui, "Nova tarefa", &format!("Em {}. Ela entra em {}.", d.projeto.nome, d.coluna.nome()));
    ui.add_space(16.0);
    if !d.projetos.is_empty() {
        let resposta = tema::chip(ui, "Projeto", &d.projeto.nome, false);
        let mut escolhido = None;
        egui::Popup::menu(&resposta).show(|ui| {
            ui.set_min_width(240.0);
            for p in &d.projetos {
                if tema::opcao_menu(ui, &p.nome, p.id == d.projeto.id) {
                    escolhido = Some(p.clone());
                    ui.close();
                }
            }
        });
        if let Some(p) = escolhido {
            let titulo = std::mem::take(&mut d.titulo);
            *d = NovaTarefa::new(p, std::mem::take(&mut d.projetos)).na_coluna(d.coluna);
            d.titulo = titulo;
        }
        ui.add_space(12.0);
    }
    let resposta = tema::campo(ui, "Título", &mut d.titulo, "Ex.: Nova tela de pedidos");
    if std::mem::take(&mut d.focar) {
        resposta.request_focus();
    }
    ui.add_space(14.0);

    if d.projeto.sem_git {
        dica(ui, &format!("Pasta sem git: os agentes trabalham direto em {}.", d.projeto.caminho));
    } else {
        rotulo(ui, "Onde os agentes trabalham");
        let atual = if d.copia { 0 } else { 1 };
        if let Some(i) = tema::segmentado(ui, &["Cópia isolada", "Direto na pasta"], atual) {
            d.copia = i == 0;
        }
        ui.add_space(10.0);
        if d.copia {
            if let Some(i) = tema::segmentado(ui, &["Branch nova", "Branch existente"], if d.nova { 0 } else { 1 }) {
                d.nova = i == 0;
            }
            ui.add_space(10.0);
            if d.nova {
                let sugestao = sugerir_branch(&d.titulo);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 190.0);
                        tema::campo_mascarado(ui, "Nome da branch", &mut d.nova_branch, &sugestao, crate::mascara::Mascara::Branch);
                    });
                    ui.vertical(|ui| {
                        ui.add_space(20.0);
                        escolher_branch(ui, "A partir de", &d.branches, &mut d.base);
                    });
                });
            } else {
                escolher_branch(ui, "Branch", &d.branches, &mut d.branch);
            }
            ui.add_space(6.0);
            dica(ui, "A cópia fica numa pasta própria, na branch da tarefa: os agentes não mexem na sua pasta de trabalho.");
        } else {
            escolher_branch(ui, "Branch", &d.branches, &mut d.branch);
            ui.add_space(6.0);
            dica(ui, &format!("Os agentes trabalham em {}, na branch que estiver nela.", d.projeto.caminho));
        }
    }
    mostrar_erro(ui, &d.erro);

    let pronto = !d.titulo.trim().is_empty();
    let (cancelar, criar) = rodape(ui, "Criar tarefa", pronto);
    if cancelar {
        return Resultado::Fechar;
    }
    if !criar {
        return Resultado::Continua;
    }
    let nova_branch = if d.nova_branch.trim().is_empty() { sugerir_branch(&d.titulo) } else { d.nova_branch.trim().to_string() };
    let branch = if d.projeto.sem_git {
        ""
    } else if d.copia && d.nova {
        &nova_branch
    } else {
        &d.branch
    };
    let pedido = api::NovaTarefa { titulo: d.titulo.trim(), branch, copia: d.copia, nova: d.nova, base: &d.base, tipo: "tarefa" };
    match api::criar_tarefa(d.projeto.id, &pedido) {
        Ok(t) => {
            // Se não der para mover, ela fica no Backlog, à vista: criar de
            // novo daria uma tarefa repetida.
            if d.coluna != Coluna::Backlog {
                let _ = api::mover_tarefa(t.id, d.coluna.chave());
            }
            Resultado::Mudou
        }
        Err(e) => {
            d.erro = Some(e);
            Resultado::Continua
        }
    }
}

fn novo_agente(ui: &mut egui::Ui, d: &mut NovoAgente) -> Resultado {
    tema::cabecalho(ui, "Adicionar agente", &format!("Abre em {}, com a conta de IA do perfil.", d.pasta));
    ui.add_space(16.0);
    rotulo(ui, "Ferramenta");
    let nomes: Vec<&str> = d.ferramentas.iter().map(|f| f.nome.as_str()).collect();
    if let Some(i) = tema::segmentado(ui, &nomes, d.ferramenta) {
        d.ferramenta = i;
    }
    ui.add_space(12.0);
    rotulo(ui, "Papel");
    if let Some(i) = tema::segmentado(ui, &PAPEIS, d.papel) {
        d.papel = i;
    }

    let claude = d.ferramentas.get(d.ferramenta).is_some_and(|f| f.id == "claude");
    if claude {
        ui.add_space(14.0);
        rotulo(ui, "Conversa");
        match &d.conversas {
            Err(e) => {
                ui.label(RichText::new(format!("Não consegui ler as conversas guardadas: {e}")).color(cores().erro).size(12.5));
            }
            Ok(conversas) => {
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    if tema::opcao_menu(ui, "Começar uma conversa nova", d.conversa.is_none()) {
                        d.conversa = None;
                    }
                    for (i, c) in conversas.sessoes.iter().enumerate() {
                        let titulo = if c.titulo.is_empty() { "(sem título)" } else { &c.titulo };
                        if tema::opcao_menu(ui, &format!("Retomar: {titulo}  ·  {}", quando(&c.alterada)), d.conversa == Some(i)) {
                            d.conversa = Some(i);
                        }
                    }
                });
                if conversas.sessoes.is_empty() {
                    dica(ui, "Nenhuma conversa do Claude Code guardada para esta pasta nesta conta.");
                }
                if conversas.aberto_fora && d.conversa.is_some() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "O Claude Code está aberto nesta pasta fora da Colmeia (no IntelliJ ou num terminal). Feche a conversa lá antes de retomar aqui, para as duas não se atropelarem.",
                        )
                        .color(cores().alerta)
                        .size(12.5),
                    );
                }
            }
        }
    }
    mostrar_erro(ui, &d.erro);

    let acao = if claude && d.conversa.is_some() { "Retomar conversa" } else { "Abrir agente" };
    let (cancelar, criar) = rodape(ui, acao, !d.ferramentas.is_empty());
    if cancelar {
        return Resultado::Fechar;
    }
    if !criar {
        return Resultado::Continua;
    }
    let ferramenta = &d.ferramentas[d.ferramenta].id;
    let sessao = match (&d.conversas, d.conversa) {
        (Ok(c), Some(i)) if claude => c.sessoes.get(i).map(|s| s.id.as_str()).unwrap_or(""),
        _ => "",
    };
    match api::criar_agente(d.tarefa, ferramenta, PAPEIS[d.papel], sessao) {
        Ok(agente) => Resultado::AgenteCriado(Box::new(agente)),
        Err(e) => {
            d.erro = Some(e);
            Resultado::Continua
        }
    }
}

fn rotulo(ui: &mut egui::Ui, texto: &str) {
    ui.label(RichText::new(texto).color(cores().suave).size(12.5));
    ui.add_space(4.0);
}

fn dica(ui: &mut egui::Ui, texto: &str) {
    ui.label(RichText::new(texto).color(cores().suave).size(12.0));
}

fn escolher_branch(ui: &mut egui::Ui, rotulo: &str, branches: &[String], escolhida: &mut String) {
    let resposta = tema::chip(ui, rotulo, escolhida, false);
    egui::Popup::menu(&resposta).show(|ui| {
        ui.set_min_width(240.0);
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for b in branches {
                if tema::opcao_menu(ui, b, b == escolhida) {
                    *escolhida = b.clone();
                    ui.close();
                }
            }
        });
    });
}

/// Nome de branch a partir do título: "Nova tela de pedidos" vira "tarefa/nova-tela-de-pedidos".
pub fn sugerir_branch(titulo: &str) -> String {
    let mut nome = String::new();
    for c in titulo.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            nome.push(c);
        } else if !nome.is_empty() && !nome.ends_with('-') {
            nome.push('-');
        }
    }
    let nome: String = nome.trim_end_matches('-').chars().take(50).collect();
    let nome = nome.trim_end_matches('-');
    if nome.is_empty() { "tarefa/nova".into() } else { format!("tarefa/{nome}") }
}

/// "2026-09-30T11:22:05.1-03:00" vira "30/09 11:22".
pub fn quando(momento: &str) -> String {
    match (momento.get(5..7), momento.get(8..10), momento.get(11..16)) {
        (Some(mes), Some(dia), Some(hora)) => format!("{dia}/{mes} {hora}"),
        _ => momento.to_string(),
    }
}

fn confirmar(ui: &mut egui::Ui, titulo: &str, texto: &str, erro: &mut Option<String>, acao: impl FnOnce() -> Result<(), String>) -> Resultado {
    tema::cabecalho(ui, titulo, texto);
    mostrar_erro(ui, erro);
    let (cancelar, remover) = rodape(ui, "Remover", true);
    if cancelar {
        return Resultado::Fechar;
    }
    if !remover {
        return Resultado::Continua;
    }
    match acao() {
        Ok(()) => Resultado::Mudou,
        Err(e) => {
            *erro = Some(e);
            Resultado::Continua
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn notas_da_versao_instalada_saem_do_changelog() {
        let changelog =
            "# Mudanças\n\n## [Não lançado]\n\n- x\n\n## [0.5.0] · 14/12/2026\n\n### Adicionado\n\n- **A:** a.\n\n## [0.4.0] · 06/10/2026\n\n- velho\n";
        assert_eq!(notas_da_versao(changelog, "0.5.0"), "### Adicionado\n\n- **A:** a.");
        assert_eq!(notas_da_versao(changelog, "0.9.9"), "");
        assert!(!notas_da_versao(CHANGELOG, VERSAO).is_empty(), "o CHANGELOG precisa ter a seção da versão do Cargo.toml");
    }

    #[test]
    fn notas_da_versao_em_titulos_itens_e_paragrafos() {
        assert_eq!(
            blocos_das_notas("### Novo\n\n- **Atualizar:** a Colmeia avisa.\n  e mostra o que mudou\n- outro\n\nObservação final."),
            vec![
                Bloco::Titulo("Novo".into()),
                Bloco::Item("**Atualizar:** a Colmeia avisa. e mostra o que mudou".into()),
                Bloco::Item("outro".into()),
                Bloco::Texto("Observação final.".into()),
            ]
        );
    }

    #[test]
    fn branch_sugerida_do_titulo() {
        assert_eq!(sugerir_branch("Nova tela de pedidos"), "tarefa/nova-tela-de-pedidos");
        assert_eq!(sugerir_branch("Correção: botão não salva!"), "tarefa/correcao-botao-nao-salva");
        assert_eq!(sugerir_branch("  "), "tarefa/nova");
    }

    #[test]
    fn data_curta() {
        assert_eq!(quando("2026-09-30T11:22:05.123-03:00"), "30/09 11:22");
    }
}
