//! A barra lateral: o trilho com os workspaces em quadrados e, ao lado, o
//! painel do workspace aberto, encaixado no cartão do conteúdo (ele é a
//! parte esquerda do cartão, com um fio entre os dois), com os projetos (uma linha fechado,
//! um cartão aberto, com as tarefas em andamento e as bolinhas dos agentes);
//! no pé dele, a abelha e o uso. A barra
//! só mostra e pede: o que é clicado volta como `Acao` para a tela principal.

use std::collections::HashMap;

use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Id, Layout, Rect, RectAlign, Response, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2};

use crate::Escopo;
use crate::abelha::{self, Abelha};
use crate::api;
use crate::dados::{AgenteTela, Coluna, Projeto, Tarefa};
use crate::tema::{self, EstadoVisual, Icone, cores};

/// Largura do trilho.
pub const TRILHO: f32 = 64.0;
/// Largura do painel (a menor, que é também a padrão; a borda direita
/// arrasta até `PAINEL_MAX`).
const PAINEL: f32 = 292.0;
const PAINEL_MAX: f32 = 560.0;
/// Abrir e recolher o painel: curto, e só o tempo da transição pede quadros.
const ANIMACAO_PAINEL: f32 = 0.2;
/// As linhas da árvore têm altura fixa: a altura de um ramo aberto se sabe
/// antes de desenhar, e abrir e fechar anima sem medir nada.
const ALTURA_PROJETO: f32 = 32.0;
/// O cabeçalho do projeto aberto, as tarefas abaixo dele e a linha do
/// que ficou de fora.
const ALTURA_CABECA: f32 = 34.0;
const ALTURA_TAREFA: f32 = 28.0;
const ALTURA_RESTO: f32 = 24.0;
/// O respiro em cima e embaixo das tarefas, no ramo aberto.
const MARGEM_CARTAO: f32 = 4.0;
/// A bolinha do agente na linha da tarefa.
const RAIO_BOLINHA: f32 = 9.0;
/// A área de clique da bolinha, maior que ela.
const ALVO_BOLINHA: f32 = 24.0;
/// A coluna da árvore: o centro do quadradinho do projeto, por onde desce o
/// fio com os pontos das tarefas, e onde começam o nome do projeto e os
/// títulos das tarefas (alinhados).
const X_FIO: f32 = 21.0;
const X_NOME: f32 = 40.0;
/// O espaço entre um projeto e o seguinte.
const ENTRE_PROJETOS: f32 = 6.0;
/// O bloco da abelha com o uso, no pé do painel.
const ALTURA_USO: f32 = 140.0;

/// O que está na tela, para marcar o item escolhido.
#[derive(Clone, Copy, PartialEq)]
pub enum Lugar {
    Visao,
    Quadro,
    Tarefa {
        id: i64,
        foco: i64,
    },
    Lousa(i64),
    /// A base de conhecimento do workspace.
    Conhecimento(i64),
    /// As rotinas do workspace.
    Rotinas(i64),
    /// Os arquivos dos projetos do workspace.
    Arquivos(i64),
    /// A tela das conversas, com a tarefa escolhida (ou nenhuma).
    Conversas(Option<i64>),
    Banco,
    Historico,
    Daily,
    Sprint,
}

/// As páginas do workspace no topo do painel (a lousa, o conhecimento, as
/// rotinas e os arquivos têm ação própria).
#[derive(Clone, Copy, PartialEq)]
pub enum Pagina {
    Visao,
    Quadro,
    Historico,
    Daily,
    Sprint,
}

/// O que a barra precisa ver da tela principal neste quadro.
pub struct Vista<'a> {
    pub projetos: &'a [Projeto],
    pub tarefas: &'a [Tarefa],
    pub perfil: Option<&'a api::Perfil>,
    pub perfis: &'a [api::Perfil],
    pub tema: tema::Escolha,
    pub escopo: Escopo,
    pub lugar: Lugar,
    /// Pedidos de consulta ao banco esperando você.
    pub pedidos_banco: usize,
    /// Quantas conexões de banco o perfil tem (o subtítulo do painel dos bancos).
    pub conexoes_banco: usize,
    pub demo: bool,
    /// Ligada ao núcleo (ou na demonstração): dá para mudar as coisas.
    pub pode: bool,
    /// Os agentes ativos estão rodando de fato (na demonstração, a carga de teste).
    pub rodando: bool,
    /// A linha de resumo embaixo do estado da abelha.
    pub linha: &'a str,
    /// O microfone aberto (o comando, o ditado ou a abelha fixa ouvindo o
    /// nome): a abelha põe o fone.
    pub fone: Option<mascote::Fone>,
    pub com_abelha: bool,
    pub agora: f64,
    /// O uso dos agentes e da conta (pela statusLine do Claude Code).
    pub uso: &'a crate::dados::Uso,
    /// As imagens dos workspaces.
    pub icones: &'a crate::icones::Icones,
    /// Sugestões dos agentes na base de conhecimento, por workspace.
    pub sugestoes: &'a std::collections::HashMap<i64, usize>,
    /// A versão nova: um botão no trilho quando há uma.
    pub atualizacao: &'a api::EstadoAtualizacao,
}

/// O que foi pedido na barra.
pub enum Acao {
    Escopo(Escopo),
    /// A logo: a Visão geral de todos os projetos.
    VisaoDeTodos,
    AbrirTarefa {
        tarefa: i64,
        agente: Option<i64>,
    },
    Lousa(i64),
    /// A base de conhecimento do workspace.
    Conhecimento(i64),
    /// As rotinas do workspace.
    Rotinas(i64),
    /// Os arquivos dos projetos do workspace.
    Arquivos(i64),
    /// A tela das conversas, já na tarefa clicada (ou só a tela).
    Conversas(Option<i64>),
    /// O nome e a imagem do workspace.
    EditarWorkspace(i64),
    /// "Apagar workspace…" no menu do quadrado.
    ApagarWorkspace(i64),
    Bancos,
    /// Novo projeto já no workspace dado; `None` começa num workspace novo.
    NovoProjeto(Option<i64>),
    /// O "+" de um projeto: uma tarefa nova já nele.
    NovaTarefa(i64),
    RemoverProjeto {
        id: i64,
        nome: String,
    },
    /// O menu do perfil abriu: a lista é lida de novo (um perfil criado em outro lugar aparece).
    LerPerfis,
    TrocarPerfil(api::Perfil),
    Entrada {
        criar: bool,
    },
    Tema(tema::Escolha),
    TempoAgentes(bool),
    AvisoCaptura(bool),
    /// Escolher o acabamento e o nome da abelha.
    Mascote,
    /// Fixar (ou desafixar) a abelha na área de trabalho.
    AbelhaFixa(bool),
    /// Abrir os ajustes do ditado por voz.
    Ditado,
    Proximo,
    Linha,
    Daily,
    /// Uma página do menu do painel, no workspace dado.
    Pagina(Pagina, i64),
    /// A abelha foi clicada: abre ou fecha o resumo (ou, com os comandos
    /// falados, abre o microfone).
    Abelha,
    /// O botão direito na abelha: o resumo, mesmo com os comandos falados.
    ResumoDaAbelha,
    /// Abrir os ajustes dos comandos falados e da voz da abelha.
    Voz,
    /// Abrir a opção da pergunta livre com IA (à parte: usa tokens).
    PerguntaIA,
    /// Ver a versão nova e atualizar.
    Atualizacao,
    /// Ver o que mudou na versão instalada.
    Novidades,
    /// Gerar o arquivo para levar a Colmeia a outro computador.
    Levar,
    /// Trazer o arquivo de outra Colmeia.
    Trazer,
    /// Procurar versão nova ao abrir a Colmeia (vale para a instalação).
    ProcurarAtualizacao(bool),
}

#[derive(Default)]
pub struct Saida {
    pub acoes: Vec<Acao>,
    /// Onde a abelha está (o resumo abre ao lado).
    pub abelha: Option<Rect>,
    /// Na tela de bancos, o miolo do painel fica para o painel dos bancos.
    pub banco: Option<PainelBanco>,
}

/// Onde a tela principal desenha o painel dos bancos (com o recorte e a
/// opacidade da animação de abrir e recolher).
pub struct PainelBanco {
    pub miolo: Rect,
    pub recorte: Rect,
    pub opacidade: f32,
}

/// O uso do agente em foco e da conta, como o `/context` e o `/usage`: o
/// contexto, a janela de 5 horas e a semana. Sem dados, a barra fica vazia.
#[derive(Default)]
pub struct Uso {
    pub contexto: Option<Medida>,
    pub cinco_horas: Option<Medida>,
    pub semana: Option<Medida>,
}

impl Uso {
    /// Monta o uso para a tela: o contexto do agente em foco e os limites que
    /// ainda não voltaram. `agora` em segundos Unix.
    fn montar(uso: &crate::dados::Uso, foco: Option<&AgenteTela>, agora: i64) -> Uso {
        let contexto = foco.and_then(|a| {
            let c = uso.contextos.get(&a.id)?;
            Some(Medida {
                fracao: c.porcentagem / 100.0, detalhe: format!("{} · {} de {} tokens", a.nome_com_papel(), milhares(c.usado), milhares(c.tamanho))
            })
        });
        let limite = |l: &Option<api::LimiteUso>| {
            l.as_ref().filter(|l| l.volta > agora).map(|l| Medida { fracao: l.porcentagem / 100.0, detalhe: l.volta_texto.clone() })
        };
        Uso { contexto, cinco_horas: limite(&uso.cinco_horas), semana: limite(&uso.semana) }
    }
}

/// "84 mil", "1,2 mi": o tamanho do contexto como se fala.
fn milhares(n: i64) -> String {
    if n < 1_000 {
        n.to_string()
    } else if n < 1_000_000 {
        format!("{} mil", n / 1_000)
    } else {
        format!("{:.1} mi", n as f64 / 1e6).replace('.', ",")
    }
}

/// Uma das três medidas: quanto já foi (de 0 a 1) e o detalhe da dica
/// (o agente, a hora em que o limite volta).
pub struct Medida {
    pub fracao: f32,
    pub detalhe: String,
}

/// Um nó da árvore que você abriu ou fechou à mão.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum No {
    Projeto(i64),
}

pub struct Lateral {
    aberto: bool,
    /// Sem projeto nenhum (e fora dos bancos) o painel não tem o que mostrar:
    /// fica recolhido, sem mexer no `aberto` escolhido, e o convite para o
    /// primeiro projeto fica no cartão do conteúdo.
    vazio: bool,
    /// O workspace do painel.
    workspace: Option<i64>,
    /// O workspace do que estava na tela no quadro anterior: quando ele
    /// muda (abriu uma tarefa de outro workspace), o painel acompanha.
    foco_anterior: Option<i64>,
    /// O painel fechou porque você foi para todos os projetos: ele volta
    /// sozinho quando você entra num workspace de novo (uma tarefa dele).
    fechado_pelo_geral: bool,
    /// O que você abriu ou fechou à mão; o resto fica no padrão (aberto o
    /// que pede você ou trabalha). Um projeto fechado à mão abre de novo
    /// quando volta a rodar.
    escolhas: HashMap<No, bool>,
    /// O padrão de cada nó no quadro anterior, para notar quando ele muda.
    padrao_anterior: HashMap<No, bool>,
    uso: Uso,
    /// De onde o `uso` foi montado: o agente em foco, a versão do uso e o
    /// minuto (um limite que voltou some sem esperar evento).
    uso_de: Option<(i64, u64, i64)>,
    /// A largura do painel que você escolheu arrastando a borda.
    largura_painel: f32,
}

impl Default for Lateral {
    fn default() -> Self {
        Lateral {
            aberto: true,
            vazio: false,
            workspace: None,
            foco_anterior: None,
            fechado_pelo_geral: false,
            escolhas: HashMap::new(),
            padrao_anterior: HashMap::new(),
            uso: Uso::default(),
            uso_de: None,
            largura_painel: ler_largura().unwrap_or(PAINEL),
        }
    }
}

/// Onde fica a largura do painel: na pasta de dados da Colmeia, como a
/// posição da abelha fixa.
fn arquivo_largura() -> Option<std::path::PathBuf> {
    Some(pasta_de_dados()?.join("lateral-largura"))
}

/// A pasta de dados da Colmeia (a mesma do núcleo), onde a tela guarda as
/// suas preferências pequenas: a largura da lateral, as datas das tarefas.
pub(crate) fn pasta_de_dados() -> Option<std::path::PathBuf> {
    let pasta = if let Some(d) = std::env::var_os("COLMEIA_DADOS") {
        std::path::PathBuf::from(d)
    } else if cfg!(windows) {
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Colmeia").join("dados")
    } else if let Some(d) = std::env::var_os("XDG_DATA_HOME") {
        std::path::PathBuf::from(d).join("colmeia")
    } else {
        std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local").join("share").join("colmeia")
    };
    Some(pasta)
}

fn ler_largura() -> Option<f32> {
    if cfg!(test) {
        return None;
    }
    let texto = std::fs::read_to_string(arquivo_largura()?).ok()?;
    texto.trim().parse::<f32>().ok().filter(|l| l.is_finite()).map(|l| l.clamp(PAINEL, PAINEL_MAX))
}

fn gravar_largura(largura: f32) {
    if cfg!(test) {
        return;
    }
    if let Some(caminho) = arquivo_largura() {
        if let Some(pasta) = caminho.parent() {
            let _ = std::fs::create_dir_all(pasta);
        }
        let _ = std::fs::write(caminho, format!("{}", largura.round()));
    }
}

/// A largura que cabe: entre a padrão e `PAINEL_MAX`, sem passar de 40% da
/// janela (o quadro precisa de lugar).
fn largura_que_cabe(desejada: f32, janela: f32) -> f32 {
    desejada.clamp(PAINEL, PAINEL_MAX.min(janela * 0.4).max(PAINEL))
}

/// Um workspace como o trilho mostra: tirado dos projetos, na ordem deles.
struct Grupo<'a> {
    id: i64,
    nome: &'a str,
    projetos: Vec<&'a Projeto>,
    /// A imagem do workspace, já carregada (sem ela, a inicial).
    icone: Option<&'a egui::TextureHandle>,
}

fn grupos<'a>(projetos: &'a [Projeto], icones: Option<&'a crate::icones::Icones>) -> Vec<Grupo<'a>> {
    let mut lista: Vec<Grupo> = Vec::new();
    for p in projetos {
        match lista.iter_mut().find(|g| g.id == p.workspace_id && g.nome == p.workspace) {
            Some(g) => g.projetos.push(p),
            None => lista.push(Grupo { id: p.workspace_id, nome: &p.workspace, projetos: vec![p], icone: icones.and_then(|i| i.do_workspace(p.workspace_id)) }),
        }
    }
    lista
}

impl Lateral {
    /// Diz se há o que mostrar no painel (antes de pedir a largura).
    pub fn com_conteudo(&mut self, ha: bool) {
        self.vazio = !ha;
    }

    /// O painel está (ou vai ficar) aberto.
    fn mostra_painel(&self) -> bool {
        self.aberto && !self.vazio
    }

    /// A largura de agora: o painel entra e sai aos poucos. O cartão do
    /// conteúdo encosta no trilho; aberto, o painel é a parte esquerda dele.
    pub fn largura(&self, ctx: &egui::Context) -> f32 {
        let janela = ctx.content_rect().width();
        TRILHO + self.abertura(ctx) * largura_que_cabe(self.largura_painel, janela)
    }

    /// O painel aparece, ainda que só em parte (abrindo ou recolhendo).
    pub fn painel_visivel(&self, ctx: &egui::Context) -> bool {
        self.abertura(ctx) > 0.0
    }

    fn abertura(&self, ctx: &egui::Context) -> f32 {
        ctx.animate_bool_with_time(Id::new("lateral-painel"), self.mostra_painel(), ANIMACAO_PAINEL)
    }

    pub fn mostrar(&mut self, ui: &mut Ui, abelha: &mut Abelha, v: &Vista) -> Saida {
        let mut saida = Saida::default();
        abelha.fone = v.fone;
        self.atualizar_uso(v);
        let grupos = grupos(v.projetos, Some(v.icones));
        self.seguir_foco(v, &grupos);
        let area = ui.max_rect();
        let t = self.abertura(ui.ctx());
        self.trilho(ui, Rect::from_min_size(area.min, vec2(TRILHO, area.height())), &grupos, abelha, v, &mut saida);
        let grupo = grupos.iter().find(|g| Some(g.id) == self.workspace);
        // Nos bancos o painel mostra as conexões, mesmo sem workspace.
        if t > 0.0 && (v.lugar == Lugar::Banco || grupo.is_some()) {
            self.painel(ui, area, grupo, abelha, v, &mut saida);
        }
        saida
    }

    /// Remonta o uso só quando muda o foco, chega uso novo ou vira o minuto.
    fn atualizar_uso(&mut self, v: &Vista) {
        let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let foco = match v.lugar {
            Lugar::Tarefa { id, foco } => v.tarefas.iter().find(|t| t.id == id).and_then(|t| t.agentes.iter().find(|a| a.id == foco)),
            _ => None,
        };
        let chave = (foco.map_or(0, |a| a.id), v.uso.versao, agora / 60);
        if self.uso_de != Some(chave) {
            self.uso = Uso::montar(v.uso, foco, agora);
            self.uso_de = Some(chave);
        }
    }

    fn seguir_foco(&mut self, v: &Vista, grupos: &[Grupo]) {
        let foco = workspace_em_foco(v);
        if foco != self.foco_anterior {
            if foco.is_some() {
                self.workspace = foco;
                if self.fechado_pelo_geral {
                    self.aberto = true;
                    self.fechado_pelo_geral = false;
                }
            }
            self.foco_anterior = foco;
        }
        if !grupos.iter().any(|g| Some(g.id) == self.workspace) {
            self.workspace = grupos.first().map(|g| g.id);
        }
    }

    /// Todos os projetos não pertencem a um workspace: o painel do anterior
    /// recolhe, para a lateral não dizer um lugar e o quadro outro.
    fn ir_para_todos(&mut self, saida: &mut Saida) {
        if self.aberto {
            self.aberto = false;
            self.fechado_pelo_geral = true;
        }
        saida.acoes.push(Acao::Escopo(Escopo::Perfil));
    }

    /// Aberto ou fechado: a sua escolha, se houver; senão o padrão. Quando o
    /// padrão passa de fechado para aberto (começou a rodar), um fechado à
    /// mão esquece a escolha e abre; quando passa para fechado, a sua escolha
    /// fica como está.
    fn aberto_no(&mut self, no: No, padrao: bool) -> bool {
        let antes = self.padrao_anterior.insert(no, padrao);
        if padrao && antes == Some(false) && self.escolhas.get(&no) == Some(&false) {
            self.escolhas.remove(&no);
        }
        self.escolhas.get(&no).copied().unwrap_or(padrao)
    }

    fn trocar(&mut self, no: No, aberto: bool) {
        self.escolhas.insert(no, !aberto);
    }

    // O trilho

    fn trilho(&mut self, ui: &mut Ui, rect: Rect, grupos: &[Grupo], abelha: &mut Abelha, v: &Vista, saida: &mut Saida) {
        let p = cores();
        ui.painter().rect_filled(rect, CornerRadius::ZERO, tema::fundo_lateral(p));
        brilho_do_pe(ui.painter(), rect);

        // O pé, de baixo para cima: perfil, tema, ajustes, recolher e, com o
        // painel recolhido, a abelha.
        let com_abelha_aqui = v.com_abelha && !self.mostra_painel();
        let altura_pe = 12.0 + 34.0 + (if self.vazio { 2.0 } else { 3.0 }) * 48.0 + if com_abelha_aqui { 48.0 } else { 0.0 } + 18.0;
        let pe = Rect::from_min_max(pos2(rect.left(), rect.bottom() - altura_pe), rect.max);
        let mut baixo = ui.new_child(UiBuilder::new().id_salt("trilho-pe").max_rect(pe.shrink2(vec2(0.0, 12.0))).layout(Layout::bottom_up(Align::Center)));
        baixo.spacing_mut().item_spacing = vec2(0.0, 8.0);
        self.pe_do_trilho(&mut baixo, abelha, v, com_abelha_aqui, saida);

        let cima = Rect::from_min_max(rect.min + vec2(0.0, 16.0), pos2(rect.right(), pe.top()));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("trilho-cima").max_rect(cima).layout(Layout::top_down(Align::Center)));
        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
        // A logo é o começo: a Visão geral de todos os projetos (o botão de
        // baixo leva ao quadro geral).
        let (logo, resposta) = ui.allocate_exact_size(vec2(TRILHO, 28.0), Sense::click());
        tema::logo(ui.painter(), logo.center(), 12.0);
        let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Visão geral de todos os projetos");
        resposta.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "logo"));
        if resposta.clicked() {
            self.ir_para_todos(saida);
            saida.acoes.pop();
            saida.acoes.push(Acao::VisaoDeTodos);
        }
        ui.add_space(4.0);

        let todos = v.escopo == Escopo::Perfil && v.lugar == Lugar::Quadro;
        if botao_do_trilho(&mut ui, Icone::Grade, todos, 0).on_hover_text("Quadro de todos os projetos").clicked() {
            self.ir_para_todos(saida);
        }

        // Os quadrados rolam quando não cabem; os botões de baixo ficam.
        let botoes = 40.0 + 21.0 + 2.0 * 50.0;
        let altura = (ui.available_height() - botoes).max(50.0);
        egui::ScrollArea::vertical()
            .id_salt("trilho-workspaces")
            .max_height(altura)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
                for g in grupos {
                    let ativo = self.mostra_painel() && self.workspace == Some(g.id);
                    let espera = abelha::esperando(v.tarefas.iter().filter(|t| g.projetos.iter().any(|p| p.id == t.projeto_id)));
                    let quadrado = quadrado_do_workspace(ui, g, ativo, espera);
                    if quadrado.clicked() {
                        self.fechado_pelo_geral = false;
                        // Nos bancos, o painel mostra as conexões: o clique
                        // no workspace leva ao quadro dele em vez de fechar.
                        if ativo && v.lugar != Lugar::Banco {
                            self.aberto = false;
                        } else {
                            self.workspace = Some(g.id);
                            self.aberto = true;
                            // A página acompanha o workspace escolhido, para
                            // o painel e o conteúdo não ficarem em lugares diferentes.
                            if let Some(acao) = ir_para_o_workspace(v, g.id) {
                                saida.acoes.push(acao);
                            }
                        }
                    }
                    if !v.demo && g.id != 0 {
                        quadrado.context_menu(|ui| {
                            ui.set_min_width(220.0);
                            if tema::opcao_menu_com(ui, "Editar workspace…", None, v.pode) {
                                saida.acoes.push(Acao::EditarWorkspace(g.id));
                                ui.close();
                            }
                            if tema::opcao_menu_com(ui, "Conhecimento", None, true) {
                                saida.acoes.push(Acao::Conhecimento(g.id));
                                ui.close();
                            }
                            if tema::opcao_menu_com(ui, "Rotinas", None, true) {
                                saida.acoes.push(Acao::Rotinas(g.id));
                                ui.close();
                            }
                            ui.separator();
                            if tema::opcao_menu_com(ui, "Apagar workspace…", None, v.pode) {
                                saida.acoes.push(Acao::ApagarWorkspace(g.id));
                                ui.close();
                            }
                        });
                    }
                }
            });
        if !v.demo && v.pode && botao_novo_workspace(&mut ui).clicked() {
            saida.acoes.push(Acao::NovoProjeto(None));
        }
        let (r, _) = ui.allocate_exact_size(vec2(TRILHO, 1.0), Sense::hover());
        ui.painter().hline(r.center().x - 14.0..=r.center().x + 14.0, r.center().y, Stroke::new(1.0, p.borda));

        if !v.demo && botao_do_trilho(&mut ui, Icone::Banco, v.lugar == Lugar::Banco, v.pedidos_banco).on_hover_text("Bancos de dados (Ctrl+Shift+K)").clicked()
        {
            saida.acoes.push(Acao::Bancos);
        }
        if !v.demo && botao_do_trilho(&mut ui, Icone::Conversa, matches!(v.lugar, Lugar::Conversas(_)), 0).on_hover_text("Conversas com os agentes").clicked() {
            saida.acoes.push(Acao::Conversas(None));
        }
    }

    fn pe_do_trilho(&mut self, ui: &mut Ui, abelha: &mut Abelha, v: &Vista, com_abelha: bool, saida: &mut Saida) {
        let p = cores();
        // Perfil: trocar, criar ou sair.
        let nome = v.perfil.map_or("", |p| p.nome.as_str());
        let (rect, _) = ui.allocate_exact_size(vec2(TRILHO, 34.0), Sense::hover());
        let circulo = Rect::from_center_size(rect.center(), vec2(34.0, 34.0));
        let resposta = ui.interact(circulo, ui.id().with("perfil"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let mouse = tema::transicao(ui, resposta.id.with("mouse"), resposta.hovered());
        let fundo = p.superficie_alta.lerp_to_gamma(p.realce, mouse);
        ui.painter().circle(circulo.center(), 17.0, fundo, Stroke::new(1.5, tema::misturar(p.superficie_alta, p.destaque, 0.55)));
        ui.painter().text(circulo.center(), egui::Align2::CENTER_CENTER, inicial(nome), tema::forte(13.0), p.destaque);
        let resposta = dica_fora_do_menu(resposta, &format!("Perfil: {nome}"));
        if resposta.clicked() && !v.demo {
            saida.acoes.push(Acao::LerPerfis);
        }
        if !v.demo {
            egui::Popup::menu(&resposta).align(RectAlign::RIGHT_END).gap(10.0).show(|ui| {
                ui.set_min_width(300.0);
                menu_do_perfil(ui, v, saida);
            });
        }

        if v.atualizacao.tem_novidade() {
            let dica = match v.atualizacao.estado.as_str() {
                "baixando" => "Baixando a versão nova".to_string(),
                "pronta" => "A versão nova entra quando os agentes fecharem".to_string(),
                "erro" => "A atualização não terminou".to_string(),
                _ => format!("Versão {} disponível", v.atualizacao.versao),
            };
            let botao = botao_do_trilho(ui, Icone::Atualizar, true, 0).on_hover_text(dica);
            if botao.clicked() {
                saida.acoes.push(Acao::Atualizacao);
            }
        }

        // Sem nada para o painel mostrar, o botão de abrir não aparece.
        if !self.vazio {
            let dica = if self.aberto { "Recolher o painel" } else { "Abrir o painel" };
            if botao_do_trilho(ui, Icone::Painel, !self.aberto, 0).on_hover_text(dica).clicked() {
                self.aberto = !self.aberto;
                self.fechado_pelo_geral = false;
            }
        }

        if com_abelha {
            let (linha, _) = ui.allocate_exact_size(vec2(TRILHO, 40.0), Sense::hover());
            let caixa = Rect::from_center_size(linha.center(), vec2(40.0, 40.0));
            let em_cima = ui.rect_contains_pointer(caixa) || abelha.resumo_aberto;
            let t = tema::transicao(ui, ui.id().with("abelha-trilho"), em_cima);
            if t > 0.0 {
                ui.painter().rect_filled(caixa, CornerRadius::same(11), tema::realce_lateral(p).gamma_multiply(t));
            }
            let resposta = abelha.mostrar(ui, caixa, caixa.shrink(3.0), Id::new("abelha-trilho"), v.agora);
            let resposta =
                if abelha.resumo_aberto { resposta } else { resposta.on_hover_text(format!("{} · {} · {}", abelha.nome, abelha.nome_do_estado(), v.linha)) };
            if resposta.clicked() {
                saida.acoes.push(Acao::Abelha);
            }
            if resposta.secondary_clicked() {
                saida.acoes.push(Acao::ResumoDaAbelha);
            }
            saida.abelha = Some(caixa);
        }
    }

    // O painel

    fn painel(&mut self, ui: &mut Ui, area: Rect, grupo: Option<&Grupo>, abelha: &mut Abelha, v: &Vista, saida: &mut Saida) {
        let p = cores();
        let t = self.abertura(ui.ctx());
        // Recolhendo, o painel escorrega para baixo do trilho e some.
        let x = area.left() + TRILHO - (1.0 - t) * 12.0;
        let largura = largura_que_cabe(self.largura_painel, ui.ctx().content_rect().width());
        let rect = Rect::from_min_max(pos2(x, area.top() + tema::MARGEM_MOLDURA), pos2(x + largura, area.bottom() - tema::MARGEM_MOLDURA));
        self.borda_de_arrastar(ui, rect, t);
        let recorte = Rect::from_min_max(pos2(area.left() + TRILHO, area.top()), area.max);
        let mut ui = ui.new_child(UiBuilder::new().id_salt("painel").max_rect(rect).layout(Layout::top_down(Align::Min)));
        ui.shrink_clip_rect(recorte);
        if t < 1.0 {
            ui.multiply_opacity(t);
        }
        tema::painel_encaixado(ui.painter(), rect, p.superficie);

        let uso = Rect::from_min_size(pos2(rect.left() + 12.0, rect.bottom() - 12.0 - ALTURA_USO), vec2(rect.width() - 24.0, ALTURA_USO));
        let miolo = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top() + 62.0), pos2(rect.right() - 10.0, uso.top() - 8.0));
        match grupo.filter(|_| v.lugar != Lugar::Banco) {
            Some(grupo) => {
                self.cabeca_do_painel(&mut ui, rect, grupo, v, saida);
                let mut miolo_ui = ui.new_child(UiBuilder::new().id_salt("painel-miolo").max_rect(miolo).layout(Layout::top_down(Align::Min)));
                miolo_ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                self.miolo(&mut miolo_ui, grupo, v, saida);
            }
            None => {
                self.cabeca_dos_bancos(&mut ui, rect, v);
                saida.banco = Some(PainelBanco { miolo, recorte: ui.clip_rect(), opacidade: t });
            }
        }

        if v.com_abelha {
            bloco_do_uso(&mut ui, uso, abelha, &self.uso, v, saida);
        } else {
            barras_de_uso(&ui, Rect::from_min_max(pos2(uso.left() + 12.0, uso.bottom() - 72.0), uso.max - vec2(12.0, 8.0)), &self.uso);
        }
    }

    /// A borda direita do painel: arrastar alarga ou estreita (nunca menos
    /// que a largura padrão), dois cliques voltam à padrão. A pega fica no
    /// vão entre o painel e o quadro, e o fio só acende com o mouse em cima.
    fn borda_de_arrastar(&mut self, ui: &mut Ui, rect: Rect, t: f32) {
        if t < 1.0 {
            return;
        }
        let p = cores();
        let pega = Rect::from_min_max(pos2(rect.right() - 4.0, rect.top() + 18.0), pos2(rect.right() + 4.0, rect.bottom() - 18.0));
        let resposta = ui.interact(pega, Id::new("lateral-borda"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let janela = ui.ctx().content_rect().width();
        if resposta.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            let atual = largura_que_cabe(self.largura_painel, janela);
            self.largura_painel = largura_que_cabe(atual + resposta.drag_delta().x, janela);
        }
        if resposta.drag_stopped() {
            gravar_largura(self.largura_painel);
        }
        if resposta.double_clicked() {
            self.largura_painel = PAINEL;
            gravar_largura(PAINEL);
        }
        let forca = tema::transicao(ui, Id::new("lateral-borda-fio"), resposta.hovered() || resposta.dragged());
        if forca > 0.0 {
            let x = rect.right() - 0.5;
            ui.painter().with_clip_rect(ui.ctx().content_rect()).vline(
                x,
                (rect.top() + 24.0)..=(rect.bottom() - 24.0),
                Stroke::new(2.0, p.destaque.gamma_multiply(forca * 0.8)),
            );
        }
        if resposta.hovered() && !resposta.dragged() {
            resposta.on_hover_text("Arraste para alargar o painel; dois cliques voltam ao tamanho padrão");
        }
    }

    /// O topo do painel na tela de bancos: o selo, o título e quantas
    /// conexões e pedidos há.
    fn cabeca_dos_bancos(&mut self, ui: &mut Ui, rect: Rect, v: &Vista) {
        let p = cores();
        let fechar = Rect::from_min_size(pos2(rect.right() - 12.0 - 28.0, rect.top() + 16.0), vec2(28.0, 28.0));
        if tema::botao_icone_em(ui, fechar, ui.id().with("recolher"), Icone::Anterior)
            .on_hover_text("Recolher o painel (as conexões vão para o lado do console)")
            .clicked()
        {
            self.aberto = false;
        }
        let selo = Rect::from_min_size(pos2(rect.left() + 16.0, rect.top() + 18.0), vec2(24.0, 24.0));
        ui.painter().rect_filled(selo, CornerRadius::same(7), p.destaque);
        tema::desenhar_icone(ui.painter(), selo.center(), Icone::Banco, tema::sobre_destaque());
        let x = selo.right() + 10.0;
        let largura = fechar.left() - 6.0 - x;
        let nome = tema::cortar(ui.painter(), "Bancos de dados", egui::TextFormat::simple(tema::forte(15.0), p.texto), largura, 1, false);
        let conexoes = if v.conexoes_banco == 1 { "1 conexão".to_string() } else { format!("{} conexões", v.conexoes_banco) };
        let sub = match v.pedidos_banco {
            0 => conexoes,
            1 => format!("{conexoes} · 1 pedido dos agentes"),
            n => format!("{conexoes} · {n} pedidos dos agentes"),
        };
        let sub = tema::cortar(ui.painter(), &sub, egui::TextFormat::simple(FontId::proportional(11.5), p.suave), largura, 1, false);
        let y = selo.center().y - (nome.size().y + sub.size().y) / 2.0;
        ui.painter().galley(pos2(x, y), nome.clone(), p.texto);
        ui.painter().galley(pos2(x, y + nome.size().y), sub, p.suave);
    }

    fn cabeca_do_painel(&mut self, ui: &mut Ui, rect: Rect, grupo: &Grupo, v: &Vista, saida: &mut Saida) {
        let p = cores();
        let fechar = Rect::from_min_size(pos2(rect.right() - 12.0 - 28.0, rect.top() + 16.0), vec2(28.0, 28.0));
        if tema::botao_icone_em(ui, fechar, ui.id().with("recolher"), Icone::Anterior).on_hover_text("Recolher o painel").clicked() {
            self.aberto = false;
        }
        let clicavel = grupo.id != 0;
        let mut direita = fechar.left();
        if clicavel && !v.demo && v.pode {
            let editar = fechar.translate(vec2(-32.0, 0.0));
            if tema::botao_icone_em(ui, editar, ui.id().with("editar"), Icone::Lapis).on_hover_text("Editar o nome e a imagem do workspace").clicked() {
                saida.acoes.push(Acao::EditarWorkspace(grupo.id));
            }
            direita = editar.left();
        }
        // O selo e o nome abrem todos os projetos do workspace.
        let titulo = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top() + 10.0), pos2(direita - 6.0, rect.top() + 50.0));
        let resposta = ui.interact(titulo, ui.id().with("titulo"), if clicavel { Sense::click() } else { Sense::hover() });
        let ativo = clicavel && v.escopo == Escopo::Workspace(grupo.id) && v.lugar == Lugar::Quadro;
        if clicavel {
            fundo_do_item(ui, &resposta, titulo, ativo, resposta.hovered());
        }
        let selo = Rect::from_min_size(pos2(titulo.left() + 6.0, titulo.center().y - 12.0), vec2(24.0, 24.0));
        match grupo.icone {
            Some(textura) => imagem_arredondada(ui, textura, selo, 7),
            None => {
                ui.painter().rect_filled(selo, CornerRadius::same(7), tema::cor_do_nome(grupo.nome));
                ui.painter().text(selo.center(), egui::Align2::CENTER_CENTER, inicial(grupo.nome), tema::forte(12.0), tema::sobre_destaque());
            }
        }
        let x = selo.right() + 10.0;
        let largura = titulo.right() - x - 6.0;
        let nome = tema::cortar(ui.painter(), grupo.nome, egui::TextFormat::simple(tema::forte(15.0), p.texto), largura, 1, false);
        let n = grupo.projetos.len();
        let quantos = if n == 1 { "1 projeto".to_string() } else { format!("{n} projetos") };
        let sub = match v.perfil {
            Some(perfil) => format!("{quantos} · {}", perfil.nome),
            None => quantos,
        };
        let sub = tema::cortar(ui.painter(), &sub, egui::TextFormat::simple(FontId::proportional(11.5), p.suave), largura, 1, false);
        let alto = nome.size().y + sub.size().y;
        let y = titulo.center().y - alto / 2.0;
        ui.painter().galley(pos2(x, y), nome.clone(), p.texto);
        ui.painter().galley(pos2(x, y + nome.size().y), sub, p.suave);
        if clicavel && resposta.on_hover_text(format!("Todos os projetos de {} (daily, sprint e quadro juntos)", grupo.nome)).clicked() {
            saida.acoes.push(Acao::Escopo(Escopo::Workspace(grupo.id)));
        }
    }

    fn miolo(&mut self, ui: &mut Ui, grupo: &Grupo, v: &Vista, saida: &mut Saida) {
        if !v.demo && grupo.id != 0 {
            let no_workspace = v.escopo != Escopo::Perfil;
            let espera = abelha::esperando(v.tarefas.iter().filter(|t| grupo.projetos.iter().any(|p| p.id == t.projeto_id)));
            if item(ui, "Visão geral", Some(Icone::Casa), v.lugar == Lugar::Visao).clicked() {
                saida.acoes.push(Acao::Pagina(Pagina::Visao, grupo.id));
            }
            let paginas = [
                (Pagina::Quadro, "Quadro", Icone::Grade, v.lugar == Lugar::Quadro && no_workspace, espera),
                (Pagina::Historico, "Histórico", Icone::Relogio, v.lugar == Lugar::Historico, 0),
                (Pagina::Daily, "Daily", Icone::Apresentar, v.lugar == Lugar::Daily, 0),
                (Pagina::Sprint, "Sprint", Icone::Calendario, v.lugar == Lugar::Sprint, 0),
            ];
            for (i, (pagina, nome, icone, ativo, conta)) in paginas.into_iter().enumerate() {
                let linha = item(ui, nome, Some(icone), ativo);
                if conta > 0 {
                    tema::contador(ui.painter(), linha.rect.right_center() - vec2(8.0, 0.0), conta, None);
                }
                if linha.clicked() {
                    saida.acoes.push(Acao::Pagina(pagina, grupo.id));
                }
                // As conversas logo abaixo do quadro, como no trilho.
                if i == 0 && item(ui, "Conversas", Some(Icone::Conversa), matches!(v.lugar, Lugar::Conversas(_))).clicked() {
                    saida.acoes.push(Acao::Conversas(None));
                }
            }
            secao(ui, "Do workspace");
            let dica = format!("Lousa do workspace {}: notas, código, imagens e ligações", grupo.nome);
            if item(ui, "Lousa", Some(Icone::Lousa), v.lugar == Lugar::Lousa(grupo.id)).on_hover_text(dica).clicked() {
                saida.acoes.push(Acao::Lousa(grupo.id));
            }
            let sugestoes = v.sugestoes.get(&grupo.id).copied().unwrap_or(0);
            let dica = match sugestoes {
                0 => "O que todo agente deste workspace já sabe ao começar".to_string(),
                1 => "1 sugestão dos agentes esperando você".to_string(),
                n => format!("{n} sugestões dos agentes esperando você"),
            };
            let linha = item(ui, "Conhecimento", Some(Icone::Livro), v.lugar == Lugar::Conhecimento(grupo.id));
            if sugestoes > 0 {
                tema::contador(ui.painter(), canto_do_contador(linha.rect), sugestoes, None);
            }
            if linha.on_hover_text(dica).clicked() {
                saida.acoes.push(Acao::Conhecimento(grupo.id));
            }
            let linha = item(ui, "Rotinas", Some(Icone::Relogio), v.lugar == Lugar::Rotinas(grupo.id));
            if linha.on_hover_text("Textos que o Claude Code escreve do quadro e dos commits, no horário ou quando você manda").clicked() {
                saida.acoes.push(Acao::Rotinas(grupo.id));
            }
            let linha = item(ui, "Arquivos", Some(Icone::Pasta), v.lugar == Lugar::Arquivos(grupo.id));
            if linha.on_hover_text("Os arquivos dos projetos do workspace, só leitura: a árvore, a busca pelo nome e no código").clicked() {
                saida.acoes.push(Acao::Arquivos(grupo.id));
            }
        }
        // Barra de rolagem sólida e fina: aparece sempre que há mais embaixo
        // e não cobre as contagens à direita.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        ui.spacing_mut().scroll.bar_width = 6.0;
        egui::ScrollArea::vertical().id_salt("painel-arvore").auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            secao(ui, "Projetos");
            for (i, projeto) in grupo.projetos.iter().enumerate() {
                if i > 0 {
                    ui.add_space(ENTRE_PROJETOS);
                }
                self.ramo_do_projeto(ui, projeto, v, saida);
            }
            if !v.demo && v.pode && item(ui, "+ Novo projeto", None, false).clicked() {
                saida.acoes.push(Acao::NovoProjeto((grupo.id != 0).then_some(grupo.id)));
            }
        });
    }

    fn ramo_do_projeto(&mut self, ui: &mut Ui, projeto: &Projeto, v: &Vista, saida: &mut Saida) {
        // As conversas soltas não entram na árvore: elas vivem na tela das conversas.
        let tarefas: Vec<&Tarefa> = v.tarefas.iter().filter(|t| t.projeto_id == projeto.id && !t.conversa).collect();
        let andamento: Vec<&Tarefa> = tarefas.iter().copied().filter(|t| em_andamento(t)).collect();
        let resto = resto_do_projeto(&tarefas);
        let tem_filhos = !andamento.is_empty() || resto.is_some();
        // As contagens em tarefas, como a abelha conta: o erro só até você abrir a tarefa.
        let contagem = Contagem {
            espera: abelha::esperando(tarefas.iter().copied()),
            erro: tarefas.iter().filter(|t| t.erro.is_some() && !t.erro_visto).count(),
            trabalhando: if v.rodando {
                tarefas.iter().filter(|t| t.agentes.iter().any(|a| a.ativo && a.visual() == EstadoVisual::Trabalhando)).count()
            } else {
                0
            },
        };
        // Abre sozinho enquanto algo pede você ou trabalha; parado, fica em linha.
        let aberto = tem_filhos && self.aberto_no(No::Projeto(projeto.id), contagem.total() > 0);
        let ativo = v.escopo == Escopo::Projeto(projeto.id) && v.lugar == Lugar::Quadro;
        let ctx = ui.ctx().clone();
        let t = abertura_do_no(&ctx, No::Projeto(projeto.id), aberto);

        // Fechado, uma linha simples; aberto, um cartão com o cabeçalho, as
        // tarefas em andamento e o que ficou de fora. No meio da transição o
        // cartão cresce a partir do cabeçalho.
        let (linha, seta, mais) = if t <= 0.0 {
            linha_do_projeto(ui, projeto, ativo, tem_filhos, &contagem)
        } else {
            let corpo = andamento.len() as f32 * ALTURA_TAREFA + if resto.is_some() { ALTURA_RESTO } else { 0.0 } + MARGEM_CARTAO * 2.0;
            let (linha, seta, mais) = cabeca_do_cartao(ui, projeto, ativo, &contagem);
            recolhivel(ui, t, corpo, |ui| {
                // O fio da árvore desce do quadradinho do projeto e passa
                // pelos pontos das tarefas; termina no centro da última.
                let topo = ui.cursor().top();
                if !andamento.is_empty() {
                    let fim = topo + MARGEM_CARTAO + (andamento.len() as f32 - 0.5) * ALTURA_TAREFA;
                    ui.painter().vline(ui.max_rect().left() + X_FIO, (topo - 4.0)..=fim, Stroke::new(1.0, cores().borda));
                }
                ui.add_space(MARGEM_CARTAO);
                for tarefa in &andamento {
                    self.linha_da_tarefa(ui, tarefa, v, saida);
                }
                if let Some(texto) = &resto {
                    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA_RESTO), Sense::click());
                    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Ver no quadro do projeto");
                    let cor = tema::cor_animada(ui, resposta.id.with("cor"), resposta.hovered(), cores().suave, cores().texto);
                    ui.painter().text(rect.left_center() + vec2(X_NOME, 0.0), egui::Align2::LEFT_CENTER, texto, FontId::proportional(11.5), cor);
                    if resposta.clicked() {
                        saida.acoes.push(Acao::Escopo(Escopo::Projeto(projeto.id)));
                    }
                }
            });
            (linha, seta, mais)
        };
        if mais && v.pode && !v.demo {
            saida.acoes.push(Acao::NovaTarefa(projeto.id));
        }
        // A seta ou dois cliques na linha abrem e fecham; o primeiro clique já leva ao quadro.
        if seta.is_some_and(|s| s.clicked()) || (tem_filhos && linha.double_clicked()) {
            self.trocar(No::Projeto(projeto.id), aberto);
        } else if linha.clicked() {
            saida.acoes.push(Acao::Escopo(Escopo::Projeto(projeto.id)));
        }
        if !v.demo {
            linha.context_menu(|ui| {
                ui.set_min_width(240.0);
                if !projeto.caminho.is_empty() {
                    tema::opcao_menu_com(ui, &projeto.caminho, None, false);
                }
                if tema::opcao_menu_com(ui, "Remover da Colmeia…", None, v.pode) {
                    saida.acoes.push(Acao::RemoverProjeto { id: projeto.id, nome: projeto.nome.clone() });
                    ui.close();
                }
            });
        }
    }

    /// Uma tarefa em andamento dentro do cartão: o ponto de estado, o título,
    /// o que ela pede (e desde quando) e as bolinhas dos agentes à direita.
    /// A linha abre a tarefa; a bolinha, a tarefa já no agente dela.
    fn linha_da_tarefa(&mut self, ui: &mut Ui, tarefa: &Tarefa, v: &Vista, saida: &mut Saida) {
        let p = cores();
        let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA_TAREFA), Sense::click());
        let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
        let ativa = matches!(v.lugar, Lugar::Tarefa { id, .. } if id == tarefa.id);
        // O realce começa depois do fio, para a árvore seguir inteira.
        let dentro = Rect::from_min_max(pos2(rect.left() + X_NOME - 8.0, rect.top()), rect.max);
        fundo_do_item(ui, &resposta, dentro, ativa, resposta.hovered());

        // As bolinhas, da direita para a esquerda, sobrepostas de leve. Quem
        // pede você vem primeiro e fica por cima; com mais de quatro, três e "+N".
        let mut agentes: Vec<&AgenteTela> = tarefa.agentes.iter().collect();
        agentes.sort_by_key(|a| !a.visual().pede_voce());
        let (mostrados, escondidos) = if agentes.len() > 4 { (&agentes[..3], agentes.len() - 3) } else { (&agentes[..], 0) };
        let mut direita = dentro.right() - 8.0;
        let mut clicada = None;
        if escondidos > 0 {
            let centro = pos2(direita - RAIO_BOLINHA, rect.center().y);
            ui.painter().circle(centro, RAIO_BOLINHA, p.superficie_alta, Stroke::new(1.5, p.borda));
            ui.painter().text(centro, egui::Align2::CENTER_CENTER, format!("+{escondidos}"), tema::forte(9.0), p.suave);
            direita -= RAIO_BOLINHA * 2.0 + 3.0;
        }
        for (i, agente) in mostrados.iter().enumerate().rev() {
            let centro = pos2(direita - RAIO_BOLINHA, rect.center().y);
            let area = Rect::from_center_size(centro, vec2(ALVO_BOLINHA, ALVO_BOLINHA));
            let r = ui.interact(area, resposta.id.with(("bolinha", agente.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let focado = matches!(v.lugar, Lugar::Tarefa { id, foco } if id == tarefa.id && foco == agente.id);
            bolinha_do_agente(ui.painter(), centro, agente, focado || r.hovered());
            if r.on_hover_text(format!("{} · {}", agente.nome_com_papel(), agente.texto_estado())).clicked() {
                clicada = Some(agente.id);
            }
            direita -= RAIO_BOLINHA * 2.0 - if i > 0 { 5.0 } else { 0.0 };
        }

        let estado = estado_da_tarefa(tarefa);
        let x = rect.left() + X_NOME;
        // O que a tarefa pede e desde quando, na cor do estado, antes das
        // bolinhas. A hora sai se não sobrar lugar para o título; o aviso
        // inteiro sai se nem assim couber.
        if let Some((texto, hora)) = aviso_da_tarefa(tarefa, estado) {
            let cor = estado.cor();
            let fonte = FontId::proportional(11.0);
            let mut g = ui.painter().layout_no_wrap(format!("{texto}{hora}"), fonte.clone(), cor);
            if !hora.is_empty() && direita - 6.0 - g.size().x - x < 120.0 {
                g = ui.painter().layout_no_wrap(texto, fonte, cor);
            }
            if direita - 6.0 - g.size().x - x >= 90.0 {
                direita -= g.size().x + 6.0;
                ui.painter().galley(pos2(direita, rect.center().y - g.size().y / 2.0), g, cor);
            }
        }
        // O ponto fica sobre o fio da árvore: um disco do fundo por baixo
        // para o fio não atravessar o ponto vazado.
        let no_fio = pos2(rect.left() + X_FIO, rect.center().y);
        ui.painter().circle_filled(no_fio, 5.5, cores().superficie);
        tema::ponto(ui.painter(), no_fio, if estado.pede_voce() { 4.0 } else { 3.5 }, estado);
        let cor = if estado == EstadoVisual::Parado { p.suave } else { p.texto };
        let fonte = if estado.pede_voce() { tema::forte(13.0) } else { FontId::proportional(13.0) };
        // Cortado em qualquer ponto: com o aviso e as bolinhas, o lugar é curto.
        let titulo = tema::cortar(ui.painter(), &tarefa.titulo, egui::TextFormat::simple(fonte, cor), (direita - 8.0 - x).max(24.0), 1, true);
        ui.painter().galley(pos2(x, rect.center().y - titulo.size().y / 2.0), titulo, cor);

        if let Some(agente) = clicada {
            saida.acoes.push(Acao::AbrirTarefa { tarefa: tarefa.id, agente: Some(agente) });
        } else if resposta.on_hover_text(&tarefa.titulo).clicked() {
            saida.acoes.push(Acao::AbrirTarefa { tarefa: tarefa.id, agente: None });
        }
    }
}

/// Para onde vai a página quando você escolhe outro workspace no trilho: a
/// mesma página do workspace novo (lousa ou conhecimento) ou o quadro dele.
/// Dos bancos vai sempre ao quadro do workspace; nas outras páginas, nada
/// muda se a página já é dele.
fn ir_para_o_workspace(v: &Vista, workspace: i64) -> Option<Acao> {
    if v.lugar == Lugar::Banco {
        // O grupo 0 (projetos sem workspace) não tem quadro próprio.
        return Some(Acao::Escopo(if workspace == 0 { Escopo::Perfil } else { Escopo::Workspace(workspace) }));
    }
    // O grupo 0 não tem página própria.
    if workspace == 0 || workspace_em_foco(v) == Some(workspace) {
        return None;
    }
    Some(match v.lugar {
        Lugar::Lousa(_) => Acao::Lousa(workspace),
        Lugar::Conhecimento(_) => Acao::Conhecimento(workspace),
        Lugar::Rotinas(_) => Acao::Rotinas(workspace),
        Lugar::Arquivos(_) => Acao::Arquivos(workspace),
        _ => Acao::Escopo(Escopo::Workspace(workspace)),
    })
}

/// O workspace do que está na tela: o da tarefa, da lousa ou do escopo.
fn workspace_em_foco(v: &Vista) -> Option<i64> {
    let do_projeto = |id: i64| v.projetos.iter().find(|p| p.id == id).map(|p| p.workspace_id);
    match v.lugar {
        Lugar::Tarefa { id, .. } => v.tarefas.iter().find(|t| t.id == id).and_then(|t| do_projeto(t.projeto_id)),
        Lugar::Lousa(ws) | Lugar::Conhecimento(ws) | Lugar::Rotinas(ws) | Lugar::Arquivos(ws) => Some(ws),
        Lugar::Visao | Lugar::Quadro | Lugar::Banco | Lugar::Conversas(_) | Lugar::Historico | Lugar::Daily | Lugar::Sprint => match v.escopo {
            Escopo::Workspace(w) => Some(w),
            Escopo::Projeto(p) => do_projeto(p),
            Escopo::Perfil => None,
        },
    }
}

/// A tarefa entra na árvore enquanto anda: trabalhando, esperando você,
/// com agente rodando ou com erro por resolver.
fn em_andamento(t: &Tarefa) -> bool {
    matches!(t.coluna, Coluna::Trabalhando | Coluna::AguardandoVoce) || t.agentes.iter().any(|a| a.ativo) || (t.erro.is_some() && t.coluna != Coluna::Concluido)
}

/// O que ficou de fora da árvore: "+ 2 em revisão · 3 concluídas".
fn resto_do_projeto(tarefas: &[&Tarefa]) -> Option<String> {
    let fora = |coluna: Coluna| tarefas.iter().filter(|t| t.coluna == coluna && !em_andamento(t)).count();
    let partes: Vec<String> = [(fora(Coluna::Revisao), "em revisão", "em revisão"), (fora(Coluna::Concluido), "concluída", "concluídas")]
        .into_iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, um, varios)| format!("{n} {}", if n == 1 { um } else { varios }))
        .collect();
    (!partes.is_empty()).then(|| format!("+ {}", partes.join(" · ")))
}

/// O estado de uma tarefa no ponto da árvore: o mais urgente dos agentes.
/// O que a tarefa pede, curto, e a hora à parte: ("pede aprovação", " · 14:32").
/// Só quando pede você; trabalhando ou parada, nada.
fn aviso_da_tarefa(t: &Tarefa, estado: EstadoVisual) -> Option<(String, String)> {
    let hora = |h: &str| if h.is_empty() { String::new() } else { format!(" · {h}") };
    match estado {
        EstadoVisual::Erro => {
            let fim = t.agentes.iter().find(|a| a.visual() == EstadoVisual::Erro).and_then(|a| a.fim.as_ref());
            Some(("com erro".to_string(), hora(fim.map_or("", |f| &f.hora))))
        }
        EstadoVisual::SuaVez => {
            let acao = match t.motivo_acao.as_str() {
                "" => "esperando você",
                "quer consultar o banco" => "quer o banco",
                "espera sua resposta" => "sua vez",
                outro => outro,
            };
            Some((acao.to_string(), hora(&t.motivo_desde)))
        }
        _ => None,
    }
}

fn estado_da_tarefa(t: &Tarefa) -> EstadoVisual {
    let estados = || t.agentes.iter().map(AgenteTela::visual);
    if t.erro.is_some() || estados().any(|e| e == EstadoVisual::Erro) {
        EstadoVisual::Erro
    } else if t.coluna == Coluna::AguardandoVoce || estados().any(EstadoVisual::espera_voce) {
        EstadoVisual::SuaVez
    } else if estados().any(|e| e == EstadoVisual::Trabalhando) {
        EstadoVisual::Trabalhando
    } else {
        EstadoVisual::Parado
    }
}

/// A letra do quadrado: a primeira letra ou número do nome.
fn inicial(nome: &str) -> String {
    nome.chars().find(|c| c.is_alphanumeric()).map_or_else(|| "·".to_string(), |c| c.to_uppercase().collect())
}

fn abertura_do_no(ctx: &egui::Context, no: No, aberto: bool) -> f32 {
    ctx.animate_bool_with_time(Id::new(("lateral-no", no)), aberto, tema::TRANSICAO)
}

/// Um ramo que abre e fecha: ocupa `altura × t` e mostra só essa parte do conteúdo.
fn recolhivel(ui: &mut Ui, t: f32, altura: f32, conteudo: impl FnOnce(&mut Ui)) {
    if t <= 0.0 {
        return;
    }
    let topo = ui.cursor().min;
    let largura = ui.available_width();
    let visivel = Rect::from_min_size(topo, vec2(largura, altura * t));
    let mut filho = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(topo, vec2(largura, altura))).layout(Layout::top_down(Align::Min)));
    filho.shrink_clip_rect(visivel);
    filho.spacing_mut().item_spacing = vec2(0.0, 0.0);
    if t < 1.0 {
        filho.multiply_opacity(t);
    }
    conteudo(&mut filho);
    ui.allocate_rect(visivel, Sense::hover());
}

/// O brilho do destaque subindo do pé do trilho.
fn brilho_do_pe(pintor: &egui::Painter, rect: Rect) {
    let p = cores();
    let alto = 220.0_f32.min(rect.height());
    let mut malha = egui::Mesh::default();
    for (y, forca) in [(rect.bottom() - alto, 0.0), (rect.bottom() - alto * 0.45, 0.06), (rect.bottom(), 0.22)] {
        let cor = p.destaque.gamma_multiply(forca);
        malha.colored_vertex(pos2(rect.left(), y), cor);
        malha.colored_vertex(pos2(rect.right(), y), cor);
    }
    for i in [0, 2] {
        malha.add_triangle(i, i + 1, i + 2);
        malha.add_triangle(i + 1, i + 3, i + 2);
    }
    pintor.add(Shape::mesh(malha));
}

/// Fundo de um item: o realce no escolhido e mais leve com o mouse em cima,
/// entrando e saindo com a transição do tema.
fn fundo_do_item(ui: &Ui, resposta: &Response, rect: Rect, ativo: bool, em_cima: bool) {
    let realce = tema::realce_lateral(cores());
    let mouse = tema::transicao(ui, resposta.id.with("mouse"), em_cima);
    let escolhido = tema::transicao(ui, resposta.id.with("ativo"), ativo);
    let forca = escolhido.max(mouse * 0.6);
    if forca > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), realce.gamma_multiply(forca));
    }
}

/// A dica só com o menu fechado (as duas juntas se cobrem).
fn dica_fora_do_menu(resposta: Response, dica: &str) -> Response {
    if egui::Popup::is_id_open(&resposta.ctx, egui::Popup::default_response_id(&resposta)) { resposta } else { resposta.on_hover_text(dica) }
}

/// O quadrado do workspace: a imagem dele ou a inicial na cor do nome. Escolhido, ele se
/// enche da cor e ganha a marca à esquerda; o contador âmbar diz quantos
/// esperam você ali.
fn quadrado_do_workspace(ui: &mut Ui, g: &Grupo, ativo: bool, espera: usize) -> Response {
    let p = cores();
    let (linha, _) = ui.allocate_exact_size(vec2(TRILHO, 40.0), Sense::hover());
    let id = ui.id().with(("workspace", g.id, g.nome));
    let resposta = ui.interact(Rect::from_center_size(linha.center(), vec2(40.0, 40.0)), id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let mouse = tema::transicao(ui, id.with("mouse"), resposta.hovered());
    let escolhido = tema::transicao(ui, id.with("ativo"), ativo);
    let rect = Rect::from_center_size(linha.center() - vec2(0.0, mouse), vec2(40.0, 40.0));
    let cor = tema::cor_do_nome(g.nome);
    let raio = egui::lerp(egui::lerp(14.0..=11.0, escolhido)..=10.0, mouse);
    let fundo = tema::misturar(p.trilho, cor, 0.16).lerp_to_gamma(cor, escolhido);
    let borda = tema::misturar(p.trilho, cor, 0.3).lerp_to_gamma(cor, escolhido);
    let pintor = ui.painter();
    if escolhido > 0.0 {
        let sombra = egui::Shadow { offset: [0, 6], blur: 14, spread: 0, color: cor.gamma_multiply(0.35 * escolhido) };
        pintor.add(sombra.as_shape(rect, CornerRadius::same(raio as u8)));
    }
    match g.icone {
        Some(textura) => {
            imagem_arredondada(ui, textura, rect, raio as u8);
            let pintor = ui.painter();
            pintor.rect_stroke(rect, CornerRadius::same(raio as u8), Stroke::new(1.0 + escolhido, borda), egui::StrokeKind::Inside);
        }
        None => {
            pintor.rect(rect, CornerRadius::same(raio as u8), fundo, Stroke::new(1.0, borda), egui::StrokeKind::Inside);
            pintor.text(rect.center(), egui::Align2::CENTER_CENTER, inicial(g.nome), tema::forte(15.0), cor.lerp_to_gamma(tema::sobre_destaque(), escolhido));
        }
    }
    let pintor = ui.painter();
    let marca = (26.0 * escolhido).max(18.0 * mouse);
    if marca > 0.5 {
        let r = Rect::from_center_size(pos2(linha.left() + 2.0, linha.center().y), vec2(4.0, marca));
        pintor.rect_filled(r, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, cor);
    }
    if espera > 0 {
        tema::contador(pintor, canto_do_contador(linha), espera, Some(p.trilho));
    }
    let dica = match espera {
        0 => g.nome.to_string(),
        1 => format!("{} · 1 espera você", g.nome),
        n => format!("{} · {n} esperam você", g.nome),
    };
    resposta.on_hover_text(dica)
}

/// A imagem do workspace com os cantos arredondados.
pub fn imagem_arredondada(ui: &Ui, textura: &egui::TextureHandle, rect: Rect, raio: u8) {
    egui::Image::from_texture(egui::load::SizedTexture::from_handle(textura)).corner_radius(raio).paint_at(ui, rect);
}

fn botao_novo_workspace(ui: &mut Ui) -> Response {
    let p = cores();
    let (linha, _) = ui.allocate_exact_size(vec2(TRILHO, 40.0), Sense::hover());
    let rect = Rect::from_center_size(linha.center(), vec2(40.0, 40.0));
    let resposta = ui.interact(rect, ui.id().with("novo-workspace"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let mouse = tema::transicao(ui, resposta.id.with("mouse"), resposta.hovered());
    if mouse > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::same(14), tema::realce_lateral(p).gamma_multiply(mouse));
    }
    // O contorno arredondado tracejado: os cantos de dentro afastados pelo raio.
    let dentro = rect.shrink(13.0);
    let mut fechado = mascote::arredondar(&[dentro.left_top(), dentro.right_top(), dentro.right_bottom(), dentro.left_bottom()], 12.0);
    fechado.push(fechado[0]);
    for forma in Shape::dashed_line(&fechado, Stroke::new(1.5, p.borda), 4.0, 3.0) {
        ui.painter().add(forma);
    }
    tema::desenhar_icone(ui.painter(), rect.center(), Icone::MaisZoom, p.suave.lerp_to_gamma(p.texto, mouse));
    resposta.on_hover_text("Novo workspace (com um projeto)")
}

/// Botão de ícone do trilho, 40 × 40, com o contador âmbar no canto.
fn botao_do_trilho(ui: &mut Ui, icone: Icone, ativo: bool, selo: usize) -> Response {
    let p = cores();
    let (linha, _) = ui.allocate_exact_size(vec2(TRILHO, 40.0), Sense::hover());
    let rect = Rect::from_center_size(linha.center(), vec2(40.0, 40.0));
    let resposta = ui.interact(rect, ui.id().with(("trilho", icone as u8)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let mouse = tema::transicao(ui, resposta.id.with("mouse"), resposta.hovered());
    let escolhido = tema::transicao(ui, resposta.id.with("ativo"), ativo);
    let pintor = ui.painter();
    if escolhido > 0.0 {
        pintor.rect_filled(rect, CornerRadius::same(11), p.destaque.gamma_multiply(0.14 * escolhido));
    }
    if mouse > 0.0 {
        pintor.rect_filled(rect, CornerRadius::same(11), tema::realce_lateral(p).gamma_multiply(mouse));
    }
    let cor = p.suave.lerp_to_gamma(p.texto, mouse).lerp_to_gamma(p.destaque, escolhido);
    tema::desenhar_icone(pintor, rect.center(), icone, cor);
    if selo > 0 {
        tema::contador(pintor, canto_do_contador(linha), selo, Some(p.trilho));
    }
    resposta
}

/// Onde fica o contador de uma linha do trilho: inteiro dentro dela (com o
/// anel), no canto de cima à direita do quadrado. Fora da linha, a rolagem
/// dos workspaces e a borda do trilho o cortavam.
fn canto_do_contador(linha: Rect) -> egui::Pos2 {
    pos2(linha.right() - 5.0, linha.top() + 11.0)
}

/// Item simples do painel (a lousa, o novo projeto).
/// O título de uma seção do painel, em caixa alta.
fn secao(ui: &mut Ui, texto: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    ui.painter().text(r.left_bottom() + vec2(10.0, -7.0), egui::Align2::LEFT_BOTTOM, texto, FontId::proportional(11.5), cores().suave);
}

/// O menu do perfil: trocar de perfil, a aparência, o que vale para os
/// agentes e para a abelha, os atalhos e a versão. Tudo o que antes ficava em
/// três botões do trilho.
fn menu_do_perfil(ui: &mut Ui, v: &Vista, saida: &mut Saida) {
    let p = cores();
    let pode = v.pode && !v.demo;
    let nome = v.perfil.map_or("", |p| p.nome.as_str());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(nome).font(tema::forte(13.5)).color(p.texto));
            let n = v.perfis.len();
            ui.label(
                egui::RichText::new(if n == 1 { "1 perfil neste computador".to_string() } else { format!("{n} perfis neste computador") })
                    .size(11.5)
                    .color(p.suave),
            );
        });
    });
    ui.add_space(4.0);
    tema::submenu(ui, "Trocar de perfil", |ui| {
        ui.set_min_width(220.0);
        for outro in v.perfis {
            let atual = v.perfil.is_some_and(|p| p.id == outro.id);
            if tema::opcao_menu(ui, &outro.nome, atual) {
                if !atual {
                    saida.acoes.push(Acao::TrocarPerfil(outro.clone()));
                }
                ui.close();
            }
        }
        ui.separator();
        if tema::opcao_menu(ui, "Criar perfil…", false) {
            saida.acoes.push(Acao::Entrada { criar: true });
            ui.close();
        }
    });

    titulo_do_menu(ui, "Aparência");
    tema::submenu(ui, &format!("Tema: {}", v.tema.nome()), |ui| {
        ui.set_min_width(160.0);
        for opcao in tema::Escolha::TODAS {
            if tema::opcao_menu(ui, opcao.nome(), opcao == v.tema) {
                if opcao != v.tema {
                    saida.acoes.push(Acao::Tema(opcao));
                }
                ui.close();
            }
        }
    });

    // O fundo: a força do favo e os cartões sólidos (o favo fica só atrás,
    // sem passar por baixo das letras). É da tela, não do perfil.
    let forca = tema::forca_do_favo();
    let solidos = tema::cartoes_solidos();
    tema::submenu(ui, &format!("Fundo: {}", forca.nome()), |ui| {
        ui.set_min_width(200.0);
        for opcao in tema::ForcaFavo::TODAS {
            if tema::opcao_menu(ui, opcao.nome(), opcao == forca) {
                tema::definir_fundo(opcao, solidos);
                ui.close();
            }
        }
    });
    if tema::opcao_menu(ui, "Cartões sólidos sobre o favo", solidos) {
        tema::definir_fundo(forca, !solidos);
        ui.close();
    }

    titulo_do_menu(ui, "Agentes");
    let tempo = v.perfil.is_some_and(|p| p.tempo_agentes);
    let aviso = v.perfil.is_some_and(|p| p.aviso_captura);
    for (texto, ligado, acao) in [
        ("Mostrar tempo dos agentes", tempo, Acao::TempoAgentes as fn(bool) -> Acao),
        ("Avisar antes de capturar um terminal", aviso, Acao::AvisoCaptura as fn(bool) -> Acao),
    ] {
        if opcao_ligada(ui, texto, ligado, pode) {
            saida.acoes.push(acao(!ligado));
            ui.close();
        }
    }

    titulo_do_menu(ui, "A abelha");
    let nome_abelha = v.perfil.map_or(api::NOME_DA_ABELHA, |p| p.mascote_nome.as_str());
    let modelo = mascote::Modelo::do_codigo(v.perfil.map_or("", |p| p.mascote_modelo.as_str())).nome();
    if tema::opcao_menu_com(ui, &format!("Abelha: {nome_abelha}"), Some(modelo), pode) {
        saida.acoes.push(Acao::Mascote);
        ui.close();
    }
    let fixa = v.perfil.is_some_and(|p| p.abelha_fixa);
    if opcao_ligada(ui, "Fixar a abelha na área de trabalho", fixa, pode) {
        saida.acoes.push(Acao::AbelhaFixa(!fixa));
        ui.close();
    }
    let ditado = if v.perfil.is_some_and(|p| p.ditado) { "ligado" } else { "desligado" };
    if tema::opcao_menu_com(ui, "Ditado por voz", Some(ditado), pode) {
        saida.acoes.push(Acao::Ditado);
        ui.close();
    }
    if canal::voz::COMANDOS_FALADOS {
        let comandos = if v.perfil.is_some_and(|p| p.voz.voz_comandos) { "ligados" } else { "desligados" };
        if tema::opcao_menu_com(ui, "Comandos falados e voz da abelha", Some(comandos), pode) {
            saida.acoes.push(Acao::Voz);
            ui.close();
        }
    }
    // A pergunta livre com IA está guardada (canal::voz::PERGUNTA_LIVRE).
    if canal::voz::PERGUNTA_LIVRE {
        let pergunta = if v.perfil.is_some_and(|p| p.voz.voz_ia) { "ligada" } else { "usa tokens" };
        if tema::opcao_menu_com(ui, "Pergunta livre com IA", Some(pergunta), pode) {
            saida.acoes.push(Acao::PerguntaIA);
            ui.close();
        }
    }

    ui.separator();
    tema::submenu(ui, "Atalhos", |ui| {
        ui.set_min_width(300.0);
        // Na demonstração os atalhos de teclado ficam desligados; daqui, só o primeiro anda.
        let itens = [
            ("Próximo que precisa de você", "Ctrl+Shift+P", true),
            ("Histórico", "Ctrl+Shift+L", !v.demo),
            ("Daily", "Ctrl+Shift+D", !v.demo),
            ("Bancos de dados", "Ctrl+Shift+K", !v.demo),
        ];
        for (i, (texto, tecla, ativa)) in itens.into_iter().enumerate() {
            if tema::opcao_menu_com(ui, texto, Some(tecla), ativa) {
                saida.acoes.push(match i {
                    0 => Acao::Proximo,
                    1 => Acao::Linha,
                    2 => Acao::Daily,
                    _ => Acao::Bancos,
                });
                ui.close();
            }
        }
    });
    if tema::opcao_menu(ui, "Levar a Colmeia…", false) {
        saida.acoes.push(Acao::Levar);
        ui.close();
    }
    if tema::opcao_menu(ui, "Trazer de outra Colmeia…", false) {
        saida.acoes.push(Acao::Trazer);
        ui.close();
    }
    // A versão: com uma nova, leva a atualizar; sem, mostra o que mudou na de agora.
    if v.atualizacao.tem_novidade() {
        if tema::opcao_menu_com(ui, &format!("Versão {} disponível", v.atualizacao.versao), Some("Atualizar"), true) {
            saida.acoes.push(Acao::Atualizacao);
            ui.close();
        }
    } else if tema::opcao_menu_com(ui, "Ver o que mudou", Some(&format!("versão {}", crate::dialogos::VERSAO)), true) {
        saida.acoes.push(Acao::Novidades);
        ui.close();
    }
    let procurar = v.atualizacao.procurar;
    if opcao_ligada(ui, "Procurar versão nova ao abrir", procurar, pode) {
        saida.acoes.push(Acao::ProcurarAtualizacao(!procurar));
        ui.close();
    }
    if tema::opcao_menu(ui, "Sair do perfil", false) {
        saida.acoes.push(Acao::Entrada { criar: false });
        ui.close();
    }
}

/// O título de um grupo do menu do perfil.
fn titulo_do_menu(ui: &mut Ui, texto: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(egui::RichText::new(texto).size(11.5).color(cores().suave));
    });
    ui.add_space(2.0);
}

/// Uma opção que liga e desliga; sem poder mudar, diz só o estado.
fn opcao_ligada(ui: &mut Ui, texto: &str, ligado: bool, pode: bool) -> bool {
    if pode { tema::opcao_menu(ui, texto, ligado) } else { tema::opcao_menu_com(ui, texto, Some(if ligado { "ligado" } else { "desligado" }), false) }
}

fn item(ui: &mut Ui, texto: &str, icone: Option<Icone>, ativo: bool) -> Response {
    let p = cores();
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    fundo_do_item(ui, &resposta, rect, ativo, resposta.hovered());
    // O item da tela aberta leva a barra de destaque na borda esquerda.
    let escolhido = tema::transicao(ui, resposta.id.with("barra"), ativo);
    if escolhido > 0.0 {
        let barra = Rect::from_min_max(pos2(rect.left() + 2.0, rect.top() + 8.0), pos2(rect.left() + 5.0, rect.bottom() - 8.0));
        ui.painter().rect_filled(barra, CornerRadius::same(2), p.destaque.gamma_multiply(escolhido));
    }
    let cor = tema::cor_animada(ui, resposta.id.with("cor"), ativo || resposta.hovered(), p.suave, p.texto);
    // O ícone fica no fio da árvore e o texto na coluna dos nomes dos projetos.
    let x = match icone {
        Some(i) => {
            tema::desenhar_icone(ui.painter(), rect.left_center() + vec2(X_FIO, 0.0), i, cor);
            X_NOME
        }
        None => 10.0,
    };
    let fonte = if ativo { tema::forte(13.5) } else { FontId::proportional(13.5) };
    ui.painter().text(rect.left_center() + vec2(x, 0.0), egui::Align2::LEFT_CENTER, texto, fonte, cor);
    resposta
}

/// A área de 20 px da seta que abre e fecha o ramo; devolvida à parte,
/// para o clique nela não abrir o item. Desenhada depois do fundo.
fn seta_do_ramo(ui: &mut Ui, linha: Rect, x: f32, aberta: bool, id: Id) -> Response {
    let area = Rect::from_min_size(pos2(linha.left() + x, linha.top()), vec2(20.0, linha.height()));
    let resposta = ui.interact(area, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resposta.on_hover_text(if aberta { "Recolher" } else { "Mostrar o que está rodando" })
}

/// A seta desenhada (a fonte não tem ▸/▾): para a direita fechada, para baixo aberta.
fn desenhar_seta(ui: &Ui, seta: &Response, aberta: bool, forca: f32) {
    let p = cores();
    let cor = (if seta.hovered() { p.texto } else { p.suave }).gamma_multiply(forca);
    let c = seta.rect.center();
    let pontas = if aberta {
        vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)]
    } else {
        vec![c + vec2(-2.0, -3.5), c + vec2(2.5, 0.0), c + vec2(-2.0, 3.5)]
    };
    ui.painter().add(Shape::convex_polygon(pontas, cor, Stroke::NONE));
}

/// Quantas tarefas do projeto esperam você, pararam com erro (ainda não
/// aberto) ou têm agente trabalhando. Sempre em tarefas, como a abelha conta.
struct Contagem {
    espera: usize,
    erro: usize,
    trabalhando: usize,
}

impl Contagem {
    fn total(&self) -> usize {
        self.espera + self.erro + self.trabalhando
    }

    /// A etiqueta do cabeçalho do cartão: o mais urgente primeiro. Sem nada,
    /// "parado" em cinza, sem fundo.
    fn etiqueta(&self) -> (String, Color32, bool) {
        let p = cores();
        if self.erro > 0 {
            (format!("{} com erro", self.erro), p.erro, true)
        } else if self.espera > 0 {
            (format!("{} {}", self.espera, if self.espera == 1 { "espera você" } else { "esperam você" }), p.alerta, true)
        } else if self.trabalhando > 0 {
            (format!("{} trabalhando", self.trabalhando), p.ok, true)
        } else {
            ("parado".to_string(), p.suave, false)
        }
    }

    /// O que a etiqueta esconde, em cinza antes dela: com erro e espera,
    /// quantas esperam; com algo pedindo você e trabalho, quantas trabalham.
    fn segundo(&self) -> Option<String> {
        if self.erro > 0 && self.espera > 0 {
            Some(format!("{} {}", self.espera, if self.espera == 1 { "espera" } else { "esperam" }))
        } else if self.erro + self.espera > 0 && self.trabalhando > 0 {
            Some(format!("{} trabalhando", self.trabalhando))
        } else {
            None
        }
    }
}

/// O quadradinho com a inicial do projeto, na linha fechada.
fn quadradinho(pintor: &egui::Painter, centro: egui::Pos2, nome: &str) {
    let p = cores();
    let rect = Rect::from_center_size(centro, vec2(22.0, 22.0));
    pintor.rect(rect, CornerRadius::same(6), p.superficie_alta, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);
    pintor.text(centro, egui::Align2::CENTER_CENTER, inicial(nome), tema::forte(11.0), p.suave);
}

/// O projeto fechado: o quadradinho com a inicial, o nome e, à direita, um
/// ponto quando algo pede você (vermelho com erro, âmbar com espera) e um
/// verde com agente trabalhando. A seta de abrir aparece com o mouse em cima.
fn linha_do_projeto(ui: &mut Ui, projeto: &Projeto, ativo: bool, tem_filhos: bool, contagem: &Contagem) -> (Response, Option<Response>, bool) {
    let p = cores();
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA_PROJETO), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    let em_cima = resposta.hovered();
    fundo_do_item(ui, &resposta, rect, ativo, em_cima);

    let (mais, mut direita) = mais_da_linha(ui, rect, resposta.id.with("mais"), em_cima, rect.right() - 8.0);
    let pintor = ui.painter();
    if contagem.erro + contagem.espera > 0 {
        pintor.circle_filled(pos2(direita - 3.5, rect.center().y), 3.5, if contagem.erro > 0 { p.erro } else { p.alerta });
        direita -= 15.0;
    }
    if contagem.trabalhando > 0 {
        pintor.circle_filled(pos2(direita - 3.5, rect.center().y), 3.5, p.ok);
        direita -= 15.0;
    }
    // A seta tem o lugar dela sempre que há o que abrir (o nome não pula);
    // ela só aparece com o mouse em cima.
    let seta = tem_filhos.then(|| seta_do_ramo(ui, rect, direita - rect.left() - 20.0, false, resposta.id.with("seta")));
    if let Some(s) = &seta {
        let mostra = tema::transicao(ui, s.id.with("mostra"), em_cima || s.hovered());
        if mostra > 0.0 {
            desenhar_seta(ui, s, false, mostra);
        }
        direita -= 22.0;
    }

    quadradinho(ui.painter(), pos2(rect.left() + X_FIO, rect.center().y), &projeto.nome);
    let fonte = if ativo { tema::forte(13.5) } else { FontId::proportional(13.5) };
    let cor =
        tema::cor_animada(ui, resposta.id.with("cor"), ativo || em_cima, if tem_filhos { p.texto } else { tema::misturar(p.suave, p.texto, 0.55) }, p.texto);
    let x = rect.left() + X_NOME;
    let nome = tema::cortar(ui.painter(), &projeto.nome, egui::TextFormat::simple(fonte, cor), (direita - 6.0 - x).max(24.0), 1, false);
    ui.painter().galley(pos2(x, rect.center().y - nome.size().y / 2.0), nome, cor);
    (resposta, seta, mais)
}

/// O "+" de uma tarefa nova no projeto, no fim da linha dele: aparece com
/// o mouse em cima da linha. Devolve se foi clicado e o x livre à esquerda.
fn mais_da_linha(ui: &mut Ui, rect: Rect, id: Id, em_cima: bool, direita: f32) -> (bool, f32) {
    let p = cores();
    let area = Rect::from_center_size(pos2(direita - 10.0, rect.center().y), vec2(20.0, 20.0));
    let r = ui.interact(area, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let mostra = tema::transicao(ui, id.with("mostra"), em_cima || r.hovered());
    if mostra > 0.0 {
        if r.hovered() {
            ui.painter().rect_filled(area, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce.gamma_multiply(mostra));
        }
        // Um "+" de duas linhas (o ícone Mais é o das reticências).
        let c = area.center();
        let cor = p.suave.gamma_multiply(mostra);
        ui.painter().line_segment([c + vec2(-4.5, 0.0), c + vec2(4.5, 0.0)], Stroke::new(1.5, cor));
        ui.painter().line_segment([c + vec2(0.0, -4.5), c + vec2(0.0, 4.5)], Stroke::new(1.5, cor));
    }
    (r.on_hover_text("Nova tarefa neste projeto").clicked(), direita - 24.0)
}

/// O cabeçalho do projeto aberto: a mesma linha do projeto fechado (o
/// quadradinho, o nome no mesmo lugar e o realce dos outros itens), com a
/// etiqueta da situação e a seta de fechar à direita. Não há cartão: as
/// tarefas descem pelo fio da árvore.
fn cabeca_do_cartao(ui: &mut Ui, projeto: &Projeto, ativo: bool, contagem: &Contagem) -> (Response, Option<Response>, bool) {
    let p = cores();
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA_CABECA), Sense::click());
    let resposta = resposta.on_hover_cursor(egui::CursorIcon::PointingHand);
    let em_cima = resposta.hovered();
    fundo_do_item(ui, &resposta, rect, ativo, em_cima);

    let seta = seta_do_ramo(ui, rect, rect.width() - 30.0, true, resposta.id.with("seta"));
    desenhar_seta(ui, &seta, true, 1.0);
    let (mais, direita) = mais_da_linha(ui, rect, resposta.id.with("mais"), em_cima, rect.right() - 30.0);
    let (texto, cor, com_fundo) = contagem.etiqueta();
    let fonte = tema::fonte_etiqueta();
    let largura_etiqueta = ui.painter().layout_no_wrap(texto.clone(), fonte.clone(), cor).size().x + if com_fundo { 12.0 } else { 0.0 };
    let x_etiqueta = direita - 4.0 - largura_etiqueta;
    if com_fundo {
        tema::etiqueta(ui.painter(), pos2(x_etiqueta, rect.center().y - 9.5), &texto, fonte, cor);
    } else {
        ui.painter().text(pos2(x_etiqueta, rect.center().y), egui::Align2::LEFT_CENTER, texto, FontId::proportional(11.5), cor);
    }

    // O segundo número, em cinza, antes da etiqueta: "3 esperam · [1 com erro]".
    // Só se sobrar lugar para o nome do projeto.
    let x = rect.left() + X_NOME;
    let mut x_livre = x_etiqueta;
    if let Some(segundo) = contagem.segundo() {
        let g = ui.painter().layout_no_wrap(format!("{segundo} ·"), FontId::proportional(11.0), p.suave);
        if x_etiqueta - 5.0 - g.size().x - x >= 80.0 {
            x_livre = x_etiqueta - 5.0 - g.size().x;
            ui.painter().galley(pos2(x_livre, rect.center().y - g.size().y / 2.0), g, p.suave);
        }
    }

    quadradinho(ui.painter(), pos2(rect.left() + X_FIO, rect.center().y), &projeto.nome);
    let cor = tema::cor_animada(ui, resposta.id.with("cor"), ativo || em_cima, tema::misturar(p.suave, p.texto, 0.8), p.texto);
    let nome = tema::cortar(ui.painter(), &projeto.nome, egui::TextFormat::simple(tema::forte(13.5), cor), (x_livre - 8.0 - x).max(24.0), 1, false);
    ui.painter().galley(pos2(x, rect.center().y - nome.size().y / 2.0), nome, cor);
    (resposta, Some(seta), mais)
}

/// A bolinha de um agente: a inicial da ferramenta com o anel na cor do
/// estado, mais grosso quando ele pede você.
fn bolinha_do_agente(pintor: &egui::Painter, centro: egui::Pos2, agente: &AgenteTela, realce: bool) {
    let p = cores();
    let estado = agente.visual();
    let cor = if estado.cheio() { estado.cor() } else { p.suave };
    let traco = if estado.pede_voce() { 2.0 } else { 1.5 };
    pintor.circle(centro, RAIO_BOLINHA, if realce { p.realce } else { p.superficie_alta }, Stroke::new(traco, cor));
    let letra = if estado.cheio() { p.texto } else { p.suave };
    pintor.text(centro, egui::Align2::CENTER_CENTER, inicial(&agente.nome()), tema::forte(10.0), letra);
}

/// O pé do painel: a abelha com o estado e a linha de resumo, e embaixo as
/// três barras do uso.
fn bloco_do_uso(ui: &mut Ui, rect: Rect, abelha: &mut Abelha, uso: &Uso, v: &Vista, saida: &mut Saida) {
    let p = cores();
    // Um cartão no pé do painel: a abelha, o estado e o uso em três linhas.
    let em_cima = ui.rect_contains_pointer(rect) || abelha.resumo_aberto;
    let t = tema::transicao(ui, Id::new("abelha-painel-fundo"), em_cima);
    let fundo = p.superficie_alta.lerp_to_gamma(p.realce, t * 0.5);
    ui.painter().rect(rect, CornerRadius::same(tema::RAIO_CARTAO), fundo, Stroke::new(1.0, p.borda), egui::StrokeKind::Inside);

    let linha = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(rect.width() - 24.0, 44.0));
    let caixa = Rect::from_min_size(linha.min, vec2(44.0, 44.0));
    ui.painter().rect_filled(caixa, CornerRadius::same(tema::RAIO_CONTROLE), p.alerta.gamma_multiply(0.1));
    let resposta = abelha.mostrar(ui, linha, caixa.shrink(2.0), Id::new("abelha-painel"), v.agora);
    if resposta.clicked() {
        saida.acoes.push(Acao::Abelha);
    }
    if resposta.secondary_clicked() {
        saida.acoes.push(Acao::ResumoDaAbelha);
    }
    saida.abelha = Some(linha);
    let x = caixa.right() + 12.0;
    let largura = linha.right() - x;
    let titulo = format!("{} · {}", abelha.nome, abelha.nome_do_estado());
    let estado = tema::cortar(ui.painter(), &titulo, egui::TextFormat::simple(tema::forte(13.0), p.texto), largura, 1, false);
    let resumo = tema::cortar(ui.painter(), v.linha, egui::TextFormat::simple(FontId::proportional(11.5), p.suave), largura, 1, false);
    let y = linha.center().y - (estado.size().y + 2.0 + resumo.size().y) / 2.0;
    ui.painter().galley(pos2(x, y), estado.clone(), p.texto);
    ui.painter().galley(pos2(x, y + estado.size().y + 2.0), resumo, p.suave);

    barras_de_uso(ui, Rect::from_min_max(pos2(rect.left() + 12.0, linha.bottom() + 12.0), rect.max - vec2(12.0, 12.0)), uso);
}

/// O uso em três linhas: o nome, a barra e o número. Sem dados, a barra fica
/// vazia, o número vira "—" e a dica diz por quê.
fn barras_de_uso(ui: &Ui, rect: Rect, uso: &Uso) {
    let p = cores();
    let alto = rect.height() / 3.0;
    for (i, (rotulo, medida, cor)) in
        [("Contexto", &uso.contexto, p.destaque), ("5 h", &uso.cinco_horas, p.ok), ("Semana", &uso.semana, p.alerta)].into_iter().enumerate()
    {
        let linha = Rect::from_min_size(pos2(rect.left(), rect.top() + i as f32 * alto), vec2(rect.width(), alto));
        let pintor = ui.painter();
        let y = linha.center().y;
        pintor.text(pos2(linha.left(), y), egui::Align2::LEFT_CENTER, rotulo, FontId::proportional(11.5), p.suave);
        let (valor, cor_valor) = match medida {
            Some(m) => (format!("{:.0}%", m.fracao.clamp(0.0, 1.0) * 100.0), p.texto),
            None => ("—".to_string(), p.suave),
        };
        pintor.text(pos2(linha.right(), y), egui::Align2::RIGHT_CENTER, valor, tema::forte(11.5), cor_valor);
        let trilho = Rect::from_min_max(pos2(linha.left() + 64.0, y - 2.0), pos2(linha.right() - 40.0, y + 2.0));
        pintor.rect_filled(trilho, CornerRadius::same(2), p.realce);
        if let Some(m) = medida {
            let cheia = Rect::from_min_size(trilho.min, vec2(trilho.width() * m.fracao.clamp(0.0, 1.0), trilho.height()));
            pintor.rect_filled(cheia, CornerRadius::same(2), cor);
        }
        let dica = match medida {
            Some(m) => format!("{rotulo} · {:.0}% · {}", m.fracao.clamp(0.0, 1.0) * 100.0, m.detalhe),
            // Os limites da conta só vêm na statusLine depois da primeira
            // resposta de um agente; ao retomar um agente, ele ainda não os sabe.
            None if rotulo == "Contexto" => "Contexto: o agente em foco ainda não informou".to_string(),
            None => format!("{rotulo}: o Claude Code informa depois da primeira resposta de um agente"),
        };
        ui.interact(linha, Id::new(("uso", i)), Sense::hover()).on_hover_text(dica);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn projeto(id: i64, workspace_id: i64, workspace: &str) -> Projeto {
        Projeto {
            id,
            nome: format!("projeto-{id}"),
            workspace_id,
            workspace: workspace.into(),
            caminho: String::new(),
            sem_git: false,
            branch_padrao: "main".into(),
            ..Default::default()
        }
    }

    #[test]
    fn workspaces_saem_dos_projetos_na_ordem() {
        let projetos = [projeto(1, 2, "Clientes"), projeto(2, 2, "Clientes"), projeto(3, 5, "Meus projetos")];
        let g = grupos(&projetos, None);
        assert_eq!(g.iter().map(|g| (g.id, g.nome, g.projetos.len())).collect::<Vec<_>>(), vec![(2, "Clientes", 2), (5, "Meus projetos", 1)]);
    }

    #[test]
    fn inicial_pula_simbolos_e_fica_maiuscula() {
        assert_eq!(inicial("clientes"), "C");
        assert_eq!(inicial("#2 open source"), "2");
        assert_eq!(inicial("ótica"), "Ó");
        assert_eq!(inicial(""), "·");
    }

    #[test]
    fn resto_diz_revisao_e_concluidas() {
        let mut tarefas = crate::dados::gerar_demo(0);
        for t in &mut tarefas {
            t.agentes.iter_mut().for_each(|a| a.ativo = false);
        }
        tarefas[0].coluna = Coluna::Revisao;
        tarefas[1].coluna = Coluna::Concluido;
        tarefas[2].coluna = Coluna::Concluido;
        tarefas[3].coluna = Coluna::Backlog;
        let refs: Vec<&Tarefa> = tarefas.iter().take(4).collect();
        assert_eq!(resto_do_projeto(&refs).as_deref(), Some("+ 1 em revisão · 2 concluídas"));
        assert_eq!(resto_do_projeto(&refs[3..]), None);
    }

    #[test]
    fn uso_mostra_o_agente_em_foco_e_os_limites_que_nao_voltaram() {
        let mut dados = crate::dados::Uso::default();
        dados.contextos.insert(7, api::ContextoUso { usado: 84_500, tamanho: 1_000_000, porcentagem: 8.45 });
        dados.cinco_horas = Some(api::LimiteUso { porcentagem: 12.0, volta: 2_000, volta_texto: "volta às 14:30".into() });
        dados.semana = Some(api::LimiteUso { porcentagem: 30.0, volta: 500, volta_texto: "volta às 09:00 de 18/10".into() });
        let agente = AgenteTela::da_api(
            &serde_json::from_str(r#"{"id":7,"tarefa_id":10,"ferramenta":"claude","papel":"dev","ativo":true,"estado":"trabalhando"}"#).unwrap(),
        );
        let uso = Uso::montar(&dados, Some(&agente), 1_000);
        let contexto = uso.contexto.expect("contexto do agente em foco");
        assert!((contexto.fracao - 0.0845).abs() < 1e-6);
        assert_eq!(contexto.detalhe, "Claude Code (dev) · 84 mil de 1,0 mi tokens");
        assert_eq!(uso.cinco_horas.map(|m| m.detalhe).as_deref(), Some("volta às 14:30"));
        // A semana já voltou: sem dados até chegar uso novo.
        assert!(uso.semana.is_none());
        // Sem agente em foco (ou de outra ferramenta), o contexto fica sem dados.
        assert!(Uso::montar(&dados, None, 1_000).contexto.is_none());
        assert_eq!(milhares(950), "950");
    }

    #[test]
    fn medida_sem_dados_e_o_padrao() {
        let uso = Uso::default();
        assert!(uso.contexto.is_none() && uso.cinco_horas.is_none() && uso.semana.is_none());
        let m = Medida { fracao: 0.4, detalhe: "Claude Code (dev)".into() };
        assert_eq!(m.detalhe, "Claude Code (dev)");
    }
}
