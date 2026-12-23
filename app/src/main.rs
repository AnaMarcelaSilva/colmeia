// No Windows a tela é um programa de janela: sem console aberto atrás dela.
#![cfg_attr(windows, windows_subsystem = "windows")]
//! Tela da Colmeia: entrada por perfil, quadro de tarefas por projeto, painel
//! da tarefa (só o terminal em foco é tempo real, com caixa de mensagem para os
//! agentes), linha do tempo com daily e sprint, e a abelha da barra lateral,
//! que resume o que mais precisa de você.
//! Fala com o núcleo em Go pelo canal local (socket Unix + token); o que muda
//! chega pelo WebSocket de eventos, sem consulta periódica.

mod abelha;
mod ajustes_voz;
mod api;
mod apresentacao;
mod arquivos;
mod banco;
mod compositor;
mod conhecimento;
mod conversas;
mod copiar;
mod dados;
mod descricao;
mod dialogos;
mod entrada;
mod eventos;
mod execucao;
mod falada;
#[cfg(test)]
mod fotos;
mod gaveta;
mod icones;
mod lateral;
mod leitura;
mod levar;
mod lousa;
mod mascara;
mod paginas;
mod pedido;
mod plano;
mod quadro;
mod registro;
mod rotinas;
mod sistema;
mod subagentes;
mod tarefa;
mod teclas;
mod tema;
mod terminal;
mod terminal_cheio;
mod terminal_clique;
mod terminal_selecao;
mod visao;
mod visivel;
mod voz;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use abelha::Abelha;
use apresentacao::{Apresentacao, Inicio};
use compositor::Compositor;
use dados::{AgenteTela, Coluna, Efeito, Projeto};
use dialogos::{Dialogo, Resultado};
use eframe::egui::{self, Color32, CornerRadius, Key, Modifiers, RichText, Stroke};
use eventos::{Mensagem, Ouvinte};
use tema::{EstadoVisual, TipoAviso, cores, texto_forte};
use terminal::{MINIATURA, SO_CARTAO, TEMPO_REAL, TerminalAgente, pedir_carga};

/// O que está na tela: todos os projetos do perfil, os de um workspace ou
/// um projeto. Vale para o quadro e para o registro (linha do tempo, daily e
/// sprint), e a barra lateral destaca o mesmo. A abelha resume o escopo.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Escopo {
    Perfil,
    Workspace(i64),
    Projeto(i64),
}

impl Escopo {
    /// O projeto está no escopo (o workspace de cada projeto vem de `projetos`, sem consulta).
    fn contem(self, projeto: i64, projetos: &[Projeto]) -> bool {
        match self {
            Escopo::Perfil => true,
            Escopo::Workspace(w) => projetos.iter().any(|p| p.id == projeto && p.workspace_id == w),
            Escopo::Projeto(p) => p == projeto,
        }
    }

    fn projeto(self) -> Option<i64> {
        match self {
            Escopo::Projeto(p) => Some(p),
            _ => None,
        }
    }

    fn recorte(self) -> api::Recorte {
        match self {
            Escopo::Perfil => api::Recorte::Perfil,
            Escopo::Workspace(w) => api::Recorte::Workspace(w),
            Escopo::Projeto(p) => api::Recorte::Projeto(p),
        }
    }

    fn do_recorte(r: api::Recorte) -> Escopo {
        match r {
            api::Recorte::Perfil => Escopo::Perfil,
            api::Recorte::Workspace(w) => Escopo::Workspace(w),
            api::Recorte::Projeto(p) => Escopo::Projeto(p),
        }
    }
}

enum Tela {
    Entrada(Box<entrada::Entrada>),
    /// A Visão geral do workspace: a home.
    Visao,
    Quadro,
    /// As tarefas em lista e a conversa com o agente da escolhida.
    Conversas,
    /// Histórico, daily ou sprint.
    Registro(registro::Aba),
    /// `foco` é o agente em tempo real (0 quando a tarefa não tem agentes).
    Tarefa {
        id: i64,
        foco: i64,
    },
    /// A lousa (quadro livre) do workspace.
    Lousa(i64),
    /// A base de conhecimento do workspace.
    Conhecimento(i64),
    /// As rotinas do workspace.
    Rotinas(i64),
    /// Os arquivos dos projetos do workspace.
    Arquivos(i64),
    /// Os bancos de dados do perfil.
    Banco,
}

/// De onde a tarefa foi aberta: o "‹" do cabeçalho volta para lá, no
/// mesmo escopo (a Visão geral de todos os projetos continua de todos).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Volta {
    tela: Destino,
    escopo: Escopo,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Destino {
    Visao,
    Quadro,
    Conversas,
    Registro(registro::Aba),
    Lousa(i64),
    Conhecimento(i64),
    Rotinas(i64),
    Arquivos(i64),
    Banco,
}

impl Destino {
    fn da_tela(tela: &Tela) -> Option<Destino> {
        Some(match *tela {
            Tela::Visao => Destino::Visao,
            Tela::Quadro => Destino::Quadro,
            Tela::Conversas => Destino::Conversas,
            Tela::Registro(aba) => Destino::Registro(aba),
            Tela::Lousa(ws) => Destino::Lousa(ws),
            Tela::Conhecimento(ws) => Destino::Conhecimento(ws),
            Tela::Rotinas(ws) => Destino::Rotinas(ws),
            Tela::Arquivos(ws) => Destino::Arquivos(ws),
            Tela::Banco => Destino::Banco,
            Tela::Entrada(_) | Tela::Tarefa { .. } => return None,
        })
    }

    fn tela(self) -> Tela {
        match self {
            Destino::Visao => Tela::Visao,
            Destino::Quadro => Tela::Quadro,
            Destino::Conversas => Tela::Conversas,
            Destino::Registro(aba) => Tela::Registro(aba),
            Destino::Lousa(ws) => Tela::Lousa(ws),
            Destino::Conhecimento(ws) => Tela::Conhecimento(ws),
            Destino::Rotinas(ws) => Tela::Rotinas(ws),
            Destino::Arquivos(ws) => Tela::Arquivos(ws),
            Destino::Banco => Tela::Banco,
        }
    }

    /// O texto do botão de voltar ("‹ Visão geral").
    fn nome(self) -> &'static str {
        match self {
            Destino::Visao => "Visão geral",
            Destino::Quadro => "Quadro",
            Destino::Conversas => "Conversas",
            Destino::Registro(registro::Aba::Historico) => "Histórico",
            Destino::Registro(registro::Aba::Daily) => "Daily",
            Destino::Registro(registro::Aba::Sprint) => "Sprint",
            Destino::Lousa(_) => "Lousa",
            Destino::Conhecimento(_) => "Conhecimento",
            Destino::Rotinas(_) => "Rotinas",
            Destino::Arquivos(_) => "Arquivos",
            Destino::Banco => "Bancos",
        }
    }
}

/// Como está a ligação com o núcleo.
#[derive(Clone, Copy, PartialEq)]
enum Conexao {
    Conectando,
    Ligado,
    Fora,
    /// O núcleo em execução é de uma versão sem eventos.
    Antigo,
}

/// O que o botão de um aviso do rodapé faz.
#[derive(Clone, Copy)]
enum AcaoAviso {
    DesfazerCaptura(i64),
    Abrir {
        tarefa: i64,
        agente: i64,
    },
    VerAbelha,
    /// O agente respondeu: ver o cartão da tarefa na Daily.
    VerPedido(i64),
    /// Os avisos da lousa: desfazer o que foi apagado, ver o que o agente
    /// acrescentou e tentar gravar de novo.
    Lousa(api::DonoLousa, AcaoLousa),
}

#[derive(Clone, Copy)]
enum AcaoLousa {
    /// Desfazer o comando de número dado (a remoção que o aviso anunciou).
    Desfazer(u64),
    Ver,
    Tentar,
}

/// Aviso passageiro no rodapé. Um por vez: o mais novo substitui o anterior.
/// A resposta do núcleo a um pedido de consulta: (id do pedido, resultado).
type RespostaPedido = (String, Result<(), String>);

struct Aviso {
    tipo: TipoAviso,
    texto: String,
    acao: Option<(&'static str, AcaoAviso)>,
    ate: f64,
}

/// Captura de um terminal: agendada para um quadro depois (para o menu ou o
/// diálogo que pediu não sair na imagem), depois pedida à janela.
enum Captura {
    Agendada { agente: i64, tarefa: i64, quadros: u8 },
    Pedida { agente: i64, tarefa: i64, area: egui::Rect, ppp: f32 },
}

/// Resultado do envio de uma captura ao núcleo (feito numa thread).
struct CapturaEnviada {
    tarefa: i64,
    resultado: Result<api::Anexo, String>,
}

/// A peça presa ao botão "Navegador": o endereço a abrir ou o aviso de que
/// não há Chrome instalado.
enum PopoverNavegador {
    Endereco { tarefa: i64, botao: egui::Rect, url: String, erro: Option<String>, focar: bool, quadros: u32 },
    SemChrome { botao: egui::Rect, quadros: u32 },
}

/// Respostas do núcleo para o navegador (pedidas numa thread).
enum RespostaNavegador {
    Aberto { tarefa: i64, url: String, resultado: Result<(), String> },
    Capturado { tarefa: i64, resultado: Result<i64, String> },
    Fechado(Result<(), String>),
}

/// Largura mínima do título no cabeçalho do painel da tarefa.
const TITULO_MINIMO: f32 = 160.0;

/// Avisos de "precisa de você" que chegam juntos viram um só.
const JUNTAR_AVISOS: f64 = 10.0;
/// Duração do clarão na borda do terminal capturado.
const CLARAO: f64 = 0.3;

struct Colmeia {
    /// O núcleo está em modo demonstração (dados de exemplo, cargas de teste e cenários simulados).
    demo: bool,
    /// Problema com o núcleo ao abrir (não iniciou, por exemplo), mostrado na faixa do topo.
    problema_nucleo: Option<String>,
    aviso: Option<Aviso>,
    perfil: Option<api::Perfil>,
    perfis: Vec<api::Perfil>,
    /// O nome do workspace em foco, para o aviso se ele for removido.
    nome_workspace: String,
    /// A opção do tempo dos agentes mandada ao núcleo e ainda sem resposta
    /// (o valor anterior, para desfazer se der erro).
    tempo_pendente: Option<(bool, Receiver<Result<(), String>>)>,
    /// As tarefas cuja montagem o montador com IA está refazendo agora.
    montando: HashSet<i64>,
    /// Quando chegou o primeiro montagem.mudou ainda não aplicado: a página
    /// busca de novo uma vez só por rajada (várias montagens seguidas), meio
    /// segundo depois do primeiro aviso.
    montagem_mudou_em: Option<f64>,
    modelo: dados::Modelo,
    branches: Vec<String>,
    /// Terminais dos agentes, pelo id do agente (na demonstração, o número do terminal de teste).
    terminais: HashMap<i64, TerminalAgente>,
    /// Ferramentas instaladas e contas do perfil, lidas quando precisa.
    ferramentas: Option<Vec<api::Ferramenta>>,
    contas: Option<Vec<api::Conta>>,
    /// Editor para abrir a pasta da tarefa (IntelliJ ou VS Code), se houver.
    editor: Option<(&'static str, &'static str)>,
    tela: Tela,
    escopo: Escopo,
    dialogo: Option<Dialogo>,
    /// Diálogo pedido por um clique: entra no quadro seguinte.
    dialogo_seguinte: Option<Dialogo>,
    abelha: Abelha,
    lateral: lateral::Lateral,
    /// O destaque do resumo e o Concluído de hoje.
    quadro: quadro::Quadro,
    sem_abelha: bool,
    /// A janela estava minimizada ou sem o foco no último quadro (o núcleo avisa a abelha fixa).
    minimizada: bool,
    /// No X11 a visibilidade vem de uma thread que escuta a janela (o egui
    /// não tem quadro ao minimizar): `Some(true)` com ela, `None` antes de tentar.
    vigia_janela: Option<bool>,
    perfil_atual: visivel::PerfilAtual,
    tema: tema::Escolha,
    favo: tema::Favo,
    gradiente: tema::Gradiente,
    compositor: Compositor,
    /// O ditado por voz (o programa colmeia-voz, aberto só quando usado).
    ditado: voz::Ditado,
    /// Os comandos falados à abelha (outro colmeia-voz, também só quando usado).
    falada: falada::Falada,
    filtro: Option<String>,
    /// Eventos do perfil aberto e o estado da ligação.
    ouvinte: Option<Ouvinte>,
    conexao: Conexao,
    /// O primeiro retrato do perfil escolhe o projeto em foco.
    primeira_carga: bool,
    /// A tarefa (e o agente) pedida na linha de comando pela abelha fixa,
    /// aberta quando o primeiro retrato chegar.
    abrir_ao_carregar: Option<(i64, Option<i64>, bool)>,
    registro: registro::Registro,
    /// A apresentação da daily ou da sprint, por cima de tudo (a tela de
    /// baixo fica guardada para a volta).
    apresentacao: Option<Box<Apresentacao>>,
    /// A janela já estava em tela cheia antes da apresentação.
    tela_cheia_antes: bool,
    /// O leitor da reunião em tela cheia (a daily ou a sprint).
    leitor_cheio: Option<registro::Aba>,
    /// Último slide visto (daily ou sprint e a tarefa), para o Shift+F5.
    ultimo_slide: Option<(bool, i64)>,
    captura: Option<Captura>,
    clarao: Option<(i64, f64)>,
    capturas: (Sender<CapturaEnviada>, Receiver<CapturaEnviada>),
    /// Quando chegaram os últimos avisos de "precisa de você".
    atencoes: Vec<f64>,
    /// Título atual da janela, para só mandar quando muda.
    titulo: String,
    /// A janela pediu atenção ao sistema e ainda não ganhou foco.
    pediu_atencao: bool,
    /// Já confirmou fechar com agentes rodando.
    pode_fechar: bool,
    /// A versão nova, como o núcleo vê; procurada uma vez ao conectar.
    atualizacao: api::EstadoAtualizacao,
    procurou_atualizacao: bool,
    /// Onde o aviso do rodapé aparece neste quadro.
    ancora_aviso: Option<egui::Pos2>,
    /// Quando cada agente respondeu um pedido pela última vez.
    respondeu_em: HashMap<i64, f64>,
    /// Navegador da tarefa: se há Chrome (lido uma vez), a caixa de endereço
    /// ou o aviso de "sem Chrome" presos ao botão, o último endereço de cada
    /// tarefa e as respostas do núcleo (abrir pode levar uns segundos).
    navegador: Option<api::InfoNavegador>,
    popover_navegador: Option<PopoverNavegador>,
    enderecos: HashMap<i64, String>,
    respostas_navegador: (Sender<RespostaNavegador>, Receiver<RespostaNavegador>),
    /// As respostas aos pedidos de consulta voltando do núcleo (aprovar com
    /// senha testa a conexão antes: pode levar uns segundos).
    respostas_pedido: (Sender<RespostaPedido>, Receiver<RespostaPedido>),
    abrindo_navegador: Option<i64>,
    /// O topo do terminal da tarefa, em pontos da janela (o navegador sem
    /// espaço ao lado fica abaixo do cabeçalho).
    topo_terminal: Option<f32>,
    /// O que o núcleo já sabe da tela: o perfil, se ela mostra algo que
    /// pode estar compartilhado (apresentação, Daily ou Sprint) e onde o
    /// navegador abre ao lado dela. Mandado só quando muda (e de novo ao
    /// reconectar); a geometria só chega depois dos primeiros quadros.
    tela_avisada: Option<(i64, bool, Option<[i32; 4]>)>,
    /// A aba da tarefa na tela (ao abrir outra tarefa, volta ao Terminal), o
    /// mosaico na aba Terminal e o que cada aba guarda por tarefa: a aba
    /// Arquivos (árvore, buscas e diff) e a Descrição.
    aba: tarefa::Aba,
    mosaico: bool,
    /// Os planos dos agentes e como a aba Terminal os mostra.
    planos: plano::Planos,
    /// Os subagentes de cada agente e o painel deles, ao lado do terminal.
    subagentes: subagentes::Subagentes,
    /// Os trechos das respostas que se copiam com um clique no terminal.
    copias: copiar::Copias,
    /// O terminal da tarefa em tela cheia (F11).
    terminal_cheio: terminal_cheio::TerminalCheio,
    abas_arquivos: HashMap<i64, arquivos::AbaArquivos>,
    /// A tela Arquivos de cada workspace.
    arquivos_ws: HashMap<i64, arquivos::AbaArquivos>,
    conversas: conversas::Conversas,
    descricoes: HashMap<i64, descricao::Descricao>,
    /// O agente escreveu a descrição sem você ver (o ponto na aba).
    novidade_na_descricao: HashSet<i64>,
    /// Lousas abertas nesta sessão (a câmera de cada uma fica lembrada), as
    /// que o agente mexeu sem você ver (o ponto na aba) e o workspace para
    /// onde o "‹ Lousa" volta.
    lousas: HashMap<api::DonoLousa, lousa::Lousa>,
    /// A tarefa que está na tela (ao abrir outra, ela começa no Terminal).
    tarefa_na_tela: Option<i64>,
    novidade_na_lousa: HashSet<i64>,
    /// De onde a tarefa na tela foi aberta.
    voltar_para: Option<Volta>,
    /// A lousa que acabou de abrir pela barra lateral: ganha o teclado no primeiro quadro.
    lousa_ativa_ao_abrir: Option<api::DonoLousa>,
    /// A lousa apresentada em tela cheia (o palco).
    palco: Option<(api::DonoLousa, Box<lousa::palco::Palco>)>,
    /// Os bancos de dados do perfil (conexões, árvore e consoles), a tela de
    /// onde Ctrl+Shift+K veio e o que você está fazendo em cada pedido de
    /// consulta de um agente.
    banco: banco::Bancos,
    /// A base de conhecimento do workspace aberto e as imagens dos workspaces.
    conhecimento: conhecimento::TelaConhecimento,
    rotinas: rotinas::TelaRotinas,
    icones: icones::Icones,
    /// O "Play" dos projetos: configurações de execução e o painel da saída.
    play: execucao::Play,
    tela_antes_do_banco: Option<Tela>,
    pedidos_consulta: HashMap<String, banco::aprovacao::Estado>,
    carga: &'static str,
    bytes: Arc<AtomicU64>,
    quadros: u64,
    // Medidor: valores do último segundo.
    ultimo_segundo: f64,
    bytes_antes: u64,
    quadros_antes: u64,
    fps: u64,
    vazao: u64,
    /// COLMEIA_FPS=1 mostra o contador de quadros também fora da demonstração (medição).
    mostrar_fps: bool,
    /// O terminal que recebe o teclado assim que a tarefa abre (o agente em foco).
    foco_pendente: Option<i64>,
}

impl Colmeia {
    fn new(cc: &eframe::CreationContext, problema: Option<String>, pedido: PedidoDeAbertura) -> Self {
        tema::instalar(&cc.egui_ctx);
        tema::carregar_fundo();
        // COLMEIA_TEMA=claro | escuro | leitura escolhe o tema antes de entrar num perfil.
        let escolha = tema::Escolha::da_chave(&std::env::var("COLMEIA_TEMA").unwrap_or_default());
        escolha.aplicar(&cc.egui_ctx);
        let demo = canal::pedir("GET", "/v1/versao").is_ok_and(|v| v.contains("\"demo\":true"));
        let bytes = Arc::new(AtomicU64::new(0));

        let mut app = Colmeia {
            demo,
            problema_nucleo: problema,
            aviso: None,
            perfil: None,
            perfis: Vec::new(),
            nome_workspace: String::new(),
            tempo_pendente: None,
            montando: HashSet::new(),
            montagem_mudou_em: None,
            modelo: dados::Modelo::default(),
            branches: Vec::new(),
            terminais: HashMap::new(),
            ferramentas: None,
            contas: None,
            editor: sistema::editor(),
            tela: Tela::Quadro,
            escopo: Escopo::Perfil,
            dialogo: None,
            dialogo_seguinte: None,
            abelha: Abelha::new(),
            lateral: lateral::Lateral::default(),
            quadro: quadro::Quadro::default(),
            sem_abelha: std::env::var("COLMEIA_SEM_ABELHA").is_ok_and(|v| v == "1"),
            minimizada: false,
            vigia_janela: None,
            perfil_atual: Default::default(),
            tema: escolha,
            favo: tema::Favo::default(),
            gradiente: tema::Gradiente::default(),
            compositor: Compositor::default(),
            ditado: voz::Ditado::default(),
            falada: falada::Falada::default(),
            filtro: None,
            ouvinte: None,
            conexao: Conexao::Ligado,
            primeira_carga: false,
            abrir_ao_carregar: None,
            registro: registro::Registro::default(),
            apresentacao: None,
            tela_cheia_antes: false,
            leitor_cheio: None,
            ultimo_slide: None,
            captura: None,
            clarao: None,
            capturas: mpsc::channel(),
            atencoes: Vec::new(),
            titulo: "Colmeia".into(),
            pediu_atencao: false,
            pode_fechar: false,
            atualizacao: api::EstadoAtualizacao::default(),
            procurou_atualizacao: false,
            ancora_aviso: None,
            respondeu_em: HashMap::new(),
            navegador: None,
            popover_navegador: None,
            enderecos: HashMap::new(),
            respostas_navegador: mpsc::channel(),
            respostas_pedido: mpsc::channel(),
            abrindo_navegador: None,
            topo_terminal: None,
            tela_avisada: None,
            aba: tarefa::Aba::Terminal,
            mosaico: false,
            terminal_cheio: Default::default(),
            abas_arquivos: HashMap::new(),
            arquivos_ws: HashMap::new(),
            conversas: conversas::Conversas::default(),
            planos: plano::Planos::default(),
            subagentes: subagentes::Subagentes::default(),
            copias: copiar::Copias::default(),
            descricoes: HashMap::new(),
            novidade_na_descricao: HashSet::new(),
            lousas: HashMap::new(),
            tarefa_na_tela: None,
            novidade_na_lousa: HashSet::new(),
            voltar_para: None,
            lousa_ativa_ao_abrir: None,
            palco: None,
            banco: banco::Bancos::novo(0),
            conhecimento: conhecimento::TelaConhecimento::default(),
            rotinas: rotinas::TelaRotinas::default(),
            icones: icones::Icones::default(),
            play: execucao::Play::default(),
            tela_antes_do_banco: None,
            pedidos_consulta: HashMap::new(),
            carga: "parada",
            bytes: bytes.clone(),
            quadros: 0,
            ultimo_segundo: 0.0,
            bytes_antes: 0,
            quadros_antes: 0,
            fps: 0,
            vazao: 0,
            mostrar_fps: std::env::var("COLMEIA_FPS").is_ok_and(|v| v == "1"),
            foco_pendente: None,
        };

        app.compositor.focar = true;
        if !demo {
            app.tela = Tela::Entrada(Box::new(entrada::Entrada::new(false)));
            // Aberta pela abelha fixa: entra direto no perfil e abre a tarefa.
            if let Some(perfil) = pedido.perfil.and_then(|id| api::perfis().ok()?.into_iter().find(|p| p.id == id)) {
                app.entrar(perfil, &cc.egui_ctx);
                app.abrir_ao_carregar = pedido.tarefa.map(|t| (t, pedido.agente, pedido.ditar));
            }
            return app;
        }

        // Modo demonstração: dados de exemplo e os terminais de teste do núcleo.
        // COLMEIA_CARTOES=500, COLMEIA_TAREFA=101 e COLMEIA_CENARIO=erro ajudam a medir sem clicar.
        app.perfil = Some(api::Perfil {
            id: 0,
            nome: "Demonstração".into(),
            tema: escolha.chave().into(),
            aviso_captura: false,
            tempo_agentes: false,
            montador: true,
            mascote_modelo: String::new(),
            mascote_nome: api::NOME_DA_ABELHA.into(),
            abelha_fixa: false,
            ditado: false,
            leitura: String::new(),
            voz: api::OpcoesVoz::default(),
        });
        app.modelo.projetos = dados::projetos_demo();
        let cartoes = std::env::var("COLMEIA_CARTOES").ok().and_then(|v| v.parse().ok()).unwrap_or(50);
        app.modelo.tarefas = dados::gerar_demo(cartoes);
        if std::env::var("COLMEIA_CENARIO").is_ok_and(|v| v == "erro")
            && let Some(t) = app.modelo.tarefas.iter_mut().find(|t| t.id == 103)
        {
            t.erro = Some("agente-6 parou: 3 testes falhando".into());
        }
        app.terminais = (0..dados::PAPEIS_DEMO.len() as i64)
            .map(|id| (id, TerminalAgente::conectar(format!("/v1/terminais/{id}"), cc.egui_ctx.clone(), bytes.clone(), SO_CARTAO)))
            .collect();
        app.escopo = Escopo::Projeto(1);
        app.carregar_branches();
        if let Some(t) = std::env::var("COLMEIA_TAREFA").ok().and_then(|v| v.parse::<i64>().ok()).and_then(|id| app.modelo.tarefas.iter().find(|t| t.id == id))
        {
            app.tela = Tela::Tarefa { id: t.id, foco: t.agentes.first().map_or(0, |a| a.id) };
        }
        app
    }

    fn medir(&mut self, agora: f64) {
        self.quadros += 1;
        if self.mostrar_fps {
            // Cada quadro no log (só com COLMEIA_FPS=1): parada, a tela não escreve nada.
            eprintln!("quadro {agora:.3}");
        }
        if agora - self.ultimo_segundo >= 1.0 {
            let bytes = self.bytes.load(Ordering::Relaxed);
            self.fps = self.quadros - self.quadros_antes;
            self.vazao = bytes - self.bytes_antes;
            self.quadros_antes = self.quadros;
            self.bytes_antes = bytes;
            self.ultimo_segundo = agora;
        }
    }

    fn avisar(&mut self, tipo: TipoAviso, texto: impl Into<String>, agora: f64) {
        let ate = agora + if tipo == TipoAviso::Neutro { 4.0 } else { 8.0 };
        self.aviso = Some(Aviso { tipo, texto: texto.into(), acao: None, ate });
    }

    fn avisar_com(&mut self, tipo: TipoAviso, texto: impl Into<String>, acao: &'static str, o_que: AcaoAviso, agora: f64) {
        self.aviso = Some(Aviso { tipo, texto: texto.into(), acao: Some((acao, o_que)), ate: agora + 8.0 });
    }

    fn erro(&mut self, texto: impl Into<String>, agora: f64) {
        self.avisar(TipoAviso::Erro, texto, agora);
    }

    /// Sem o núcleo, nada de criar, mover ou remover: a tela mostra, mas não pede.
    fn pode_mudar(&self) -> bool {
        self.demo || self.conexao == Conexao::Ligado
    }

    // Perfil e eventos

    fn entrar(&mut self, perfil: api::Perfil, ctx: &egui::Context) {
        // O perfil anterior deixa de estar na tela.
        if let Some((anterior, true, _)) = self.tela_avisada.take() {
            avisar_apresentando(anterior, false, None);
        }
        self.tema = tema::Escolha::da_chave(&perfil.tema);
        self.tema.aplicar(ctx);
        leitura::carregar(perfil.id, &perfil.leitura);
        self.perfis = api::perfis().unwrap_or_default();
        self.filtro = None;
        self.tela = Tela::Quadro;
        // Os terminais do perfil anterior saem da tela; no núcleo eles continuam rodando.
        self.terminais.clear();
        self.contas = None;
        self.modelo = dados::Modelo::default();
        self.registro = registro::Registro::default();
        self.apresentacao = None;
        self.ultimo_slide = None;
        self.escopo = Escopo::Perfil;
        // As lousas do perfil anterior gravam o que falta antes de sair.
        for l in self.lousas.values_mut() {
            l.gravar_ja();
        }
        self.lousas.clear();
        self.aba = tarefa::Aba::Terminal;
        self.tarefa_na_tela = None;
        self.abas_arquivos.clear();
        self.arquivos_ws.clear();
        self.planos.esquecer();
        self.subagentes.esquecer();
        self.copias = copiar::Copias::default();
        self.descricoes.clear();
        self.novidade_na_descricao.clear();
        self.novidade_na_lousa.clear();
        self.voltar_para = None;
        self.palco = None;
        // As senhas e os consoles do perfil anterior ficam para trás.
        self.banco = banco::Bancos::novo(perfil.id);
        self.banco.nome_perfil = perfil.nome.clone();
        // O ditado do perfil anterior fecha (o microfone e o modelo junto),
        // e os comandos falados seguem as opções do perfil novo.
        self.ditado.desligar();
        self.falada.desligar();
        if !self.demo {
            self.falada.ajustar(Some(&perfil), ctx);
        }
        self.abelha.vestir(&perfil.mascote_modelo, &perfil.mascote_nome);
        // A abelha fixa volta com a Colmeia (se já estiver aberta, a nova sai sozinha).
        if perfil.abelha_fixa
            && !self.demo
            && let Err(e) = sistema::abrir_abelha_fixa(perfil.id)
        {
            eprintln!("abrindo a abelha fixa: {e}");
        }
        self.tela_antes_do_banco = None;
        self.pedidos_consulta.clear();
        // O retrato do quadro chega pela thread de eventos, fora da thread da tela.
        self.ouvinte = Some(Ouvinte::iniciar(perfil.id, ctx.clone()));
        self.conexao = Conexao::Conectando;
        self.primeira_carga = true;
        self.perfil = Some(perfil);
    }

    /// Aplica o que a thread de eventos mandou desde o último quadro. Uma
    /// rajada (dez agentes mudando juntos) é aplicada inteira num quadro só.
    fn receber_eventos(&mut self, ctx: &egui::Context, agora: f64) {
        let Some(ouvinte) = &self.ouvinte else { return };
        let mensagens: Vec<Mensagem> = ouvinte.recebe.try_iter().collect();
        if mensagens.is_empty() {
            return;
        }
        let mut atencoes = Vec::new();
        let (mut linha_mudou, mut estado_mudou) = (false, false);
        // O nome do workspace em foco, para o aviso se ele sumir.
        if let Escopo::Workspace(w) = self.escopo
            && let Some(p) = self.modelo.projetos.iter().find(|p| p.workspace_id == w)
        {
            self.nome_workspace = p.workspace.clone();
        }
        // Novidade para a apresentação: o que não veio dela mesma (nota e anexos).
        let mut de_fora = false;
        for m in mensagens {
            match m {
                Mensagem::Quadro(q) => {
                    self.modelo.carregar(q);
                    self.conectar_agentes(ctx);
                    if self.primeira_carga {
                        self.primeira_carga = false;
                        self.escopo = self.modelo.projetos.first().map_or(Escopo::Perfil, |p| Escopo::Projeto(p.id));
                        self.carregar_branches();
                        if let Some((tarefa, agente, ditar)) = self.abrir_ao_carregar.take() {
                            self.abrir_tarefa(tarefa, agente);
                            if ditar {
                                self.ditar_na_tarefa(tarefa, ctx);
                            }
                        }
                    }
                    if let Escopo::Projeto(id) = self.escopo
                        && !self.modelo.projetos.iter().any(|p| p.id == id)
                    {
                        self.escopo = Escopo::Perfil;
                    }
                    self.conferir_workspace(agora);
                    if matches!(self.conexao, Conexao::Fora | Conexao::Antigo) {
                        self.avisar(TipoAviso::Neutro, "Conectado de novo", agora);
                        // O núcleo pode ter reiniciado: esquece o que ele sabia da
                        // tela e se havia Chrome (lido de novo no próximo clique).
                        self.tela_avisada = None;
                        self.navegador = None;
                        // E se há chaveiro (o diálogo de senha diz onde ela vai ficar).
                        self.banco.recarregar(ctx);
                        self.play.recarregar();
                    }
                    self.conexao = Conexao::Ligado;
                    if !self.procurou_atualizacao && !self.demo {
                        self.procurou_atualizacao = true;
                        self.procurar_atualizacao(agora);
                    }
                    linha_mudou = true;
                    for l in self.lousas.values_mut() {
                        l.recarregar(ctx);
                    }
                }
                Mensagem::Evento(e) => {
                    linha_mudou |= e.entra_na_linha();
                    // A opção do tempo mudou (aqui ou em outra tela): o perfil
                    // guarda, e o registro esconde na hora ou busca de novo.
                    if let dados::Evento::PerfilTempoAgentes { perfil_id, mostrar, .. } = &e
                        && let Some(p) = self.perfil.as_mut().filter(|p| p.id == *perfil_id)
                    {
                        p.tempo_agentes = *mostrar;
                    }
                    if let dados::Evento::PerfilMontador { perfil_id, ligado, .. } = &e
                        && let Some(p) = self.perfil.as_mut().filter(|p| p.id == *perfil_id)
                    {
                        p.montador = *ligado;
                    }
                    if let dados::Evento::MontagemMontando { tarefa_id, montando, .. } = &e {
                        if *montando {
                            self.montando.insert(*tarefa_id);
                        } else {
                            self.montando.remove(tarefa_id);
                        }
                    }
                    // A montagem de uma tarefa mudou: a página busca o deck de novo
                    // (juntando a rajada) e a apresentação se atualiza no mesmo
                    // slide, sem "Novidades".
                    if let dados::Evento::MontagemMudou { tarefa_id, .. } = &e {
                        self.montando.remove(tarefa_id);
                        match self.apresentacao.as_mut() {
                            Some(a) => a.atualizar_pelo_agente(ctx),
                            None => {
                                self.montagem_mudou_em.get_or_insert(agora);
                            }
                        }
                    }
                    // A pauta mudou (ordem, visto, daily apresentada): a página
                    // busca de novo, juntando a rajada.
                    if matches!(e, dados::Evento::PautaMudou { .. } | dados::Evento::DailyApresentada { .. }) {
                        match self.apresentacao.as_mut() {
                            Some(a) => a.atualizar_pelo_agente(ctx),
                            None => {
                                self.montagem_mudou_em.get_or_insert(agora);
                            }
                        }
                    }
                    if let dados::Evento::PerfilMascote { perfil_id, modelo, nome, .. } = &e
                        && let Some(p) = self.perfil.as_mut().filter(|p| p.id == *perfil_id)
                    {
                        p.mascote_modelo = modelo.clone();
                        p.mascote_nome = nome.clone();
                        self.abelha.vestir(modelo, nome);
                    }
                    if let dados::Evento::PerfilAbelhaFixa { perfil_id, ligada, .. } = &e
                        && let Some(p) = self.perfil.as_mut().filter(|p| p.id == *perfil_id)
                    {
                        p.abelha_fixa = *ligada;
                    }
                    if let dados::Evento::PerfilDitado { perfil_id, ligado, .. } = &e
                        && let Some(p) = self.perfil.as_mut().filter(|p| p.id == *perfil_id)
                    {
                        p.ditado = *ligado;
                        self.ditado_mudou(*ligado);
                    }
                    if let dados::Evento::PerfilVoz { perfil_id, voz, .. } = &e
                        && let Some(p) = self.perfil.as_mut().filter(|p| p.id == *perfil_id)
                    {
                        p.voz = voz.clone();
                        self.falada.ajustar(self.perfil.as_ref(), ctx);
                        if let Some(Dialogo::Voz(d)) = &mut self.dialogo {
                            d.opcoes = voz.clone();
                        }
                    }
                    if let (dados::Evento::VozModelo { pacote, estado, baixados, tamanho, erro, .. }, Some(Dialogo::Voz(d))) = (&e, &mut self.dialogo) {
                        d.progresso(
                            pacote,
                            api::EstadoVoz { estado: estado.clone(), baixados: *baixados, tamanho: *tamanho, erro: erro.clone(), caminho: String::new() },
                        );
                    }
                    if let (dados::Evento::VozModelo { pacote, estado, baixados, tamanho, erro, .. }, Some(Dialogo::Ditado(d))) = (&e, &mut self.dialogo) {
                        d.modelos.progresso(
                            pacote,
                            api::EstadoVoz { estado: estado.clone(), baixados: *baixados, tamanho: *tamanho, erro: erro.clone(), caminho: String::new() },
                        );
                    }
                    if let dados::Evento::Atualizacao { estado, .. } = &e {
                        self.atualizacao_mudou(estado.clone(), ctx);
                    }
                    if let dados::Evento::TelaAbrir { tarefa_id, agente_id, ditar, .. } = &e {
                        self.atender_abertura(*tarefa_id, *agente_id, ctx);
                        if *ditar && *tarefa_id != 0 {
                            self.ditar_na_tarefa(*tarefa_id, ctx);
                        }
                    }
                    if let dados::Evento::LousaMudou { lousa_id, dono, elementos, removidos, agente_id, .. } = &e {
                        self.lousa_mudou(*lousa_id, *dono, elementos.clone(), removidos, *agente_id, agora);
                    }
                    if let dados::Evento::NotaAtualizada { tarefa_id, agente_id, .. } = &e {
                        self.nota_mudou(*tarefa_id, *agente_id, ctx);
                    }
                    if let dados::Evento::PaginaMudou { tarefa_id, .. } = &e
                        && let Some(a) = self.abas_arquivos.get_mut(tarefa_id)
                    {
                        a.paginas_mudaram(ctx);
                    }
                    // Nota e anexos que a própria apresentação mudou não são novidade;
                    // os que vieram de fora (outra tela, a API) são.
                    if let (dados::Evento::NotaAtualizada { tarefa_id, agente_id, .. }, Some(a)) = (&e, self.apresentacao.as_mut())
                        && *agente_id != 0
                    {
                        a.nota_do_agente(*tarefa_id);
                    }
                    let tarefa_mudada = match &e {
                        dados::Evento::NotaAtualizada { tarefa_id, .. } | dados::Evento::AnexoAdicionado { tarefa_id, .. } => Some(*tarefa_id),
                        _ => None,
                    };
                    let proprio = match (&e, self.apresentacao.as_mut()) {
                        (dados::Evento::NotaAtualizada { tarefa_id, .. }, Some(a)) => a.evento_proprio(apresentacao::Proprio::Nota, *tarefa_id),
                        (dados::Evento::AnexoAdicionado { tarefa_id, .. }, Some(a)) => a.evento_proprio(apresentacao::Proprio::AnexoNovo, *tarefa_id),
                        (dados::Evento::AnexoRemovido { tarefa_id, .. }, Some(a)) => a.evento_proprio(apresentacao::Proprio::AnexoRemovido, *tarefa_id),
                        (dados::Evento::DailyFora { tarefa_id, .. }, Some(a)) => a.evento_proprio(apresentacao::Proprio::ForaDaDaily, *tarefa_id),
                        _ => false,
                    };
                    de_fora |= e.entra_na_linha() && !proprio;
                    // O agente respondendo um pedido (a nota e as capturas chegam
                    // uma a uma): o slide se atualiza sozinho, sem sair dali.
                    if let (Some(t), false, Some(a)) = (tarefa_mudada, proprio, self.apresentacao.as_mut())
                        && self.modelo.pedidos.iter().any(|p| {
                            p.tarefa_id == t
                                && (p.aberto() || (p.estado == "respondido" && self.respondeu_em.get(&p.agente_id).is_some_and(|r| agora - r < 120.0)))
                        })
                    {
                        a.atualizar_pelo_agente(ctx);
                    }
                    estado_mudou |= matches!(e, dados::Evento::AgenteEstado { .. });
                    if let Some((tipo, texto)) = self.play.evento(&e) {
                        self.avisar(tipo, &texto, agora);
                    }
                    for efeito in self.modelo.aplicar(e) {
                        match efeito {
                            Efeito::Conectar(id) => {
                                if self.terminais.get(&id).is_none_or(|t| t.encerrado()) {
                                    let t = TerminalAgente::conectar(format!("/v1/agentes/{id}/terminal"), ctx.clone(), self.bytes.clone(), SO_CARTAO);
                                    self.terminais.insert(id, t);
                                }
                            }
                            Efeito::Soltar(id) => {
                                self.terminais.remove(&id);
                                self.compositor.esquecer(id);
                            }
                            Efeito::Concluiu { tarefa, projeto } => self.abelha.concluiu(tarefa, projeto, agora),
                            // O agente que acabou de responder um pedido espera você: é o
                            // normal, e o aviso "respondeu · Ver" fica no lugar.
                            // Também não chama quem espera só para receber um pedido da fila.
                            Efeito::Atencao { agente, erro: false, .. }
                                if self.respondeu_em.get(&agente).is_some_and(|t| agora - t < 30.0)
                                    || self.modelo.pedidos.iter().any(|p| p.agente_id == agente && p.estado == "fila") => {}
                            Efeito::Atencao { tarefa, agente, texto, erro } => atencoes.push((tarefa, agente, texto, erro)),
                            Efeito::Recarregar => {
                                for l in self.lousas.values_mut() {
                                    l.recarregar(ctx);
                                }
                            }
                            // Um agente quer consultar o banco: um aviso só, fora da apresentação
                            // e fora da tarefa dele (lá o cartão do pedido já aparece).
                            Efeito::PedidoDeConsulta { tarefa, agente, texto } => {
                                let na_tela = matches!(self.tela, Tela::Tarefa { id, .. } if id == tarefa);
                                if self.apresentacao.is_none() && !na_tela {
                                    self.avisar_com(TipoAviso::Alerta, texto, "Ver", AcaoAviso::Abrir { tarefa, agente }, agora);
                                }
                                let focada = ctx.input(|i| i.viewport().focused.unwrap_or(true));
                                if !focada && !self.pediu_atencao {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
                                    self.pediu_atencao = true;
                                }
                            }
                            Efeito::Plano { agente, abrir } => self.planos.mudou(agente, abrir),
                            Efeito::Conexoes { conexao, consulta } => {
                                if consulta {
                                    self.banco.houve_consulta(ctx, conexao);
                                } else {
                                    self.banco.recarregar(ctx);
                                }
                            }
                            Efeito::PedidoRespondido { tarefa, agente, titulo } => {
                                self.respondeu_em.insert(agente, agora);
                                match self.apresentacao.as_mut() {
                                    // Na apresentação: o slide se atualiza e a faixa avisa.
                                    Some(a) => a.pedido_respondido(ctx, tarefa, &titulo),
                                    // Fora dela, o aviso fica até ser visto ou fechado.
                                    None => {
                                        self.avisar_com(
                                            TipoAviso::Neutro,
                                            format!("O agente respondeu em «{titulo}»"),
                                            "Ver",
                                            AcaoAviso::VerPedido(tarefa),
                                            agora,
                                        );
                                        if let Some(a) = &mut self.aviso {
                                            a.ate = f64::INFINITY;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Mensagem::Desconectado => self.conexao = Conexao::Fora,
                Mensagem::Antigo => self.conexao = Conexao::Antigo,
                Mensagem::Aviso(texto) => self.erro(texto, agora),
            }
        }
        if let Tela::Tarefa { id, .. } = self.tela
            && !self.modelo.tarefas.iter().any(|t| t.id == id)
        {
            self.tela = Tela::Quadro;
        }
        self.conferir_workspace(agora);
        if linha_mudou {
            // A aba Linha do tempo da tarefa busca de novo quando aparecer.
            self.registro.tarefa_mudou();
        }
        if let Some(a) = &mut self.apresentacao {
            // Na apresentação, os slides não mudam sozinhos: aparece "Novidades · R atualiza".
            a.novidades |= de_fora;
            if linha_mudou || estado_mudou {
                self.registro.marcar_suja();
            }
        } else if let Tela::Registro(aba) = self.tela {
            let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
            if linha_mudou {
                self.registro.novidade(aba, perfil, ctx);
            } else if estado_mudou {
                self.registro.estado_mudou(aba, perfil, ctx);
            }
        } else if linha_mudou || estado_mudou {
            // Fora da tela, o registro só fica marcado; busca ao voltar.
            self.registro.marcar_suja();
        }
        self.chamar_atencao(atencoes, ctx, agora);
    }

    /// Aplica a rajada de montagem.mudou meio segundo depois do primeiro
    /// aviso: a página do registro busca de novo uma vez (fora dela, só fica
    /// marcada). Na apresentação o aviso já foi aplicado na hora.
    fn aplicar_montagens_mudadas(&mut self, ctx: &egui::Context, agora: f64) {
        const JUNTAR: f64 = 0.5;
        let Some(desde) = self.montagem_mudou_em else { return };
        if agora - desde < JUNTAR {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(JUNTAR - (agora - desde)));
            return;
        }
        self.montagem_mudou_em = None;
        if self.apresentacao.is_some() {
            return;
        }
        if let Tela::Registro(aba) = self.tela {
            let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
            self.registro.novidade(aba, perfil, ctx);
        } else {
            self.registro.marcar_suja();
        }
    }

    /// Um agente passou a precisar de você. Se ele não está na tela, aparece um
    /// aviso (vários em pouco tempo viram um só); com a janela sem foco, ela
    /// pede atenção ao sistema uma vez por lote.
    fn chamar_atencao(&mut self, atencoes: Vec<(i64, i64, String, bool)>, ctx: &egui::Context, agora: f64) {
        if atencoes.is_empty() {
            return;
        }
        // Com a janela sem foco, nada está "na tela": quem abriu a tarefa e
        // foi para o navegador também precisa saber. O filtro vale só para o
        // aviso dentro da janela.
        let focada = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if !focada && !self.pediu_atencao {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
            self.pediu_atencao = true;
        }
        let na_tela = |tarefa: i64| matches!(self.tela, Tela::Tarefa { id, .. } if id == tarefa);
        let fora_da_tela: Vec<_> = atencoes.into_iter().filter(|(t, ..)| !na_tela(*t)).collect();
        if fora_da_tela.is_empty() {
            return;
        }
        self.atencoes.retain(|t| agora - t < JUNTAR_AVISOS);
        self.atencoes.extend(fora_da_tela.iter().map(|_| agora));
        let erro = fora_da_tela.iter().any(|a| a.3);
        let tipo = if erro { TipoAviso::Erro } else { TipoAviso::Alerta };
        if self.atencoes.len() > 1 {
            let n = self.atencoes.len();
            self.avisar_com(tipo, format!("{n} agentes precisam de você"), "Ver", AcaoAviso::VerAbelha, agora);
        } else {
            let (tarefa, agente, texto, _) = fora_da_tela.into_iter().next().expect("um aviso");
            self.avisar_com(tipo, texto, "Abrir", AcaoAviso::Abrir { tarefa, agente }, agora);
        }
    }

    /// Quantos agentes do perfil precisam de você agora.
    fn esperando_voce(&self) -> usize {
        self.modelo.tarefas.iter().flat_map(|t| &t.agentes).filter(|a| a.visual().pede_voce() && (a.visual() != EstadoVisual::Erro || !a.erro_visto)).count()
    }

    /// Título da janela: "Colmeia · 2 esperando você" só com a janela sem foco.
    fn atualizar_titulo(&mut self, ctx: &egui::Context) {
        let focada = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        // Ao ganhar foco, o pedido de atenção é desligado (uma vez só).
        if focada && self.pediu_atencao {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Reset));
            self.pediu_atencao = false;
        }
        let n = if focada { 0 } else { self.esperando_voce() };
        let titulo = if n == 0 { "Colmeia".to_string() } else { format!("Colmeia · {n} esperando você") };
        if titulo != self.titulo {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(titulo.clone()));
            self.titulo = titulo;
        }
    }

    /// Liga a tela aos terminais dos agentes que estão rodando no núcleo e
    /// solta os que não existem mais. Os parados guardam o que ficou na tela.
    fn conectar_agentes(&mut self, ctx: &egui::Context) {
        if self.demo {
            return;
        }
        let todos: Vec<(i64, bool)> = self.modelo.tarefas.iter().flat_map(|t| t.agentes.iter().map(|a| (a.id, a.ativo))).collect();
        self.terminais.retain(|id, _| todos.iter().any(|(a, _)| a == id));
        for (id, ativo) in todos {
            if ativo && self.terminais.get(&id).is_none_or(|t| t.encerrado()) {
                self.terminais.insert(id, TerminalAgente::conectar(format!("/v1/agentes/{id}/terminal"), ctx.clone(), self.bytes.clone(), SO_CARTAO));
            }
        }
    }

    /// Retrato novo do quadro, pedido direto (quando uma mudança foi recusada
    /// e a tela precisa voltar ao que o núcleo tem).
    fn refazer_quadro(&mut self, ctx: &egui::Context) {
        if let Some(perfil) = &self.perfil
            && let Ok(q) = api::quadro(perfil.id)
        {
            self.modelo.carregar(q);
            self.conectar_agentes(ctx);
        }
    }

    /// Ferramentas que o perfil pode abrir como agente: as instaladas que o perfil
    /// escolheu (ou todas as instaladas, se não escolheu nenhuma) e um terminal comum.
    fn opcoes_de_agente(&mut self) -> Vec<dialogos::Opcao> {
        let perfil = self.perfil.as_ref().map(|p| p.id);
        let contas = self.contas.get_or_insert_with(|| perfil.and_then(|p| api::contas(p).ok()).unwrap_or_default());
        let instaladas = self.ferramentas.get_or_insert_with(|| api::ferramentas().unwrap_or_default());
        let mut opcoes: Vec<dialogos::Opcao> = instaladas
            .iter()
            .filter(|f| f.instalada && (contas.is_empty() || contas.iter().any(|c| c.ferramenta == f.id)))
            .map(|f| dialogos::Opcao { id: f.id.clone(), nome: f.nome.clone() })
            .collect();
        opcoes.push(dialogos::Opcao { id: "shell".into(), nome: "Terminal".into() });
        opcoes
    }

    fn adicionar_agente(&mut self, tarefa: i64, retomar: bool) {
        let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == tarefa) else {
            return;
        };
        let pasta = t.pasta.clone();
        let opcoes = self.opcoes_de_agente();
        self.dialogo = Some(Dialogo::NovoAgente(dialogos::NovoAgente::new(tarefa, pasta, opcoes, retomar)));
    }

    /// O agente acabou de ser criado: liga o terminal e põe em foco. A tarefa
    /// sai do Backlog sozinha (regra do núcleo, chega pelos eventos).
    fn agente_criado(&mut self, a: api::Agente, ctx: &egui::Context) {
        let terminal = TerminalAgente::conectar(format!("/v1/agentes/{}/terminal", a.id), ctx.clone(), self.bytes.clone(), TEMPO_REAL);
        self.terminais.insert(a.id, terminal);
        if let Some(t) = self.modelo.tarefas.iter_mut().find(|t| t.id == a.tarefa_id) {
            match t.agentes.iter_mut().find(|x| x.id == a.id) {
                Some(x) => *x = AgenteTela::da_api(&a),
                None => t.agentes.push(AgenteTela::da_api(&a)),
            }
            t.derivar();
        }
        // Criado a partir das conversas, a conversa nova aparece ali mesmo.
        if matches!(self.tela, Tela::Conversas) {
            self.conversas.escolher(a.tarefa_id);
        } else {
            self.tela = Tela::Tarefa { id: a.tarefa_id, foco: a.id };
        }
    }

    fn iniciar_agente(&mut self, id: i64, ctx: &egui::Context, agora: f64) {
        match api::iniciar_agente(id) {
            Ok(_) => {
                let terminal = TerminalAgente::conectar(format!("/v1/agentes/{id}/terminal"), ctx.clone(), self.bytes.clone(), TEMPO_REAL);
                self.terminais.insert(id, terminal);
            }
            Err(e) => self.erro(format!("Não consegui iniciar o agente: {e}"), agora),
        }
    }

    /// Para o agente sem tirá-lo da tarefa: a conversa fica parada e
    /// "Retomar conversa" liga de novo.
    fn parar_agente(&mut self, id: i64, agora: f64) {
        if let Err(e) = api::parar_agente(id) {
            return self.erro(format!("Não consegui parar o agente: {e}"), agora);
        }
        for t in &mut self.modelo.tarefas {
            if let Some(a) = t.agentes.iter_mut().find(|a| a.id == id) {
                a.ativo = false;
                t.derivar();
            }
        }
    }

    fn remover_agente(&mut self, id: i64, agora: f64) {
        // Parar um agente que rodava não move a tarefa: a tela pergunta o que fazer.
        let parado = self.modelo.tarefas.iter().find(|t| t.agentes.iter().any(|a| a.id == id && a.ativo)).map(|t| Dialogo::AgenteParado {
            tarefa: t.id,
            titulo: t.titulo.clone(),
            coluna: t.coluna,
            copia: t.em_copia,
            escolha: None,
            erro: None,
        });
        if let Err(e) = api::remover_agente(id) {
            return self.erro(format!("Não consegui remover o agente: {e}"), agora);
        }
        // Abre no próximo quadro: o clique que parou o agente fecharia o diálogo
        // (conta como clique fora dele).
        self.dialogo_seguinte = parado;
        self.terminais.remove(&id);
        self.compositor.esquecer(id);
        for t in &mut self.modelo.tarefas {
            t.agentes.retain(|a| a.id != id);
            t.derivar();
        }
        if let Tela::Tarefa { id: tarefa, foco } = self.tela
            && foco == id
        {
            let proximo = self.modelo.tarefas.iter().find(|t| t.id == tarefa).and_then(|t| t.agentes.first()).map_or(0, |a| a.id);
            self.tela = Tela::Tarefa { id: tarefa, foco: proximo };
        }
    }

    fn carregar_branches(&mut self) {
        self.branches = if self.demo {
            dados::BRANCHES_DEMO.iter().map(|b| b.to_string()).collect()
        } else if let Escopo::Projeto(id) = self.escopo {
            api::branches(id).unwrap_or_default()
        } else {
            let escopo = self.escopo;
            let projetos = &self.modelo.projetos;
            let mut todas: Vec<String> = self.modelo.tarefas.iter().filter(|t| escopo.contem(t.projeto_id, projetos)).map(|t| t.branch.clone()).collect();
            todas.sort();
            todas.dedup();
            todas
        };
    }

    /// O workspace em foco ficou sem projetos (todos removidos): volta para
    /// todos os projetos, com um aviso neutro.
    fn conferir_workspace(&mut self, agora: f64) {
        if let Escopo::Workspace(w) = self.escopo
            && !self.modelo.projetos.iter().any(|p| p.workspace_id == w)
        {
            self.escopo = Escopo::Perfil;
            self.carregar_branches();
            let nome = if self.nome_workspace.is_empty() { String::new() } else { format!(" {}", self.nome_workspace) };
            self.avisar(TipoAviso::Neutro, format!("O workspace{nome} foi removido; mostrando todos os projetos."), agora);
        }
    }

    /// Os projetos do escopo atual, na ordem da barra lateral.
    fn projetos_no_escopo(&self) -> Vec<&Projeto> {
        let escopo = self.escopo;
        self.modelo.projetos.iter().filter(|p| escopo.contem(p.id, &self.modelo.projetos)).collect()
    }

    fn mudar_escopo(&mut self, escopo: Escopo) {
        self.escopo = escopo;
        self.voltar_para = None;
        // O registro acompanha o escopo; o painel da tarefa volta ao quadro.
        if !matches!(self.tela, Tela::Registro(_)) {
            self.tela = Tela::Quadro;
        }
        self.filtro = None;
        self.carregar_branches();
    }

    /// Uma página do menu do painel. Vinda de todos os projetos, ela passa a
    /// olhar o workspace do painel; dentro dele (ou de um projeto dele), o
    /// escopo fica como está.
    fn abrir_pagina(&mut self, pagina: lateral::Pagina, ws: i64) {
        let dentro = match self.escopo {
            Escopo::Workspace(w) => w == ws,
            Escopo::Projeto(id) => self.modelo.projetos.iter().any(|p| p.id == id && p.workspace_id == ws),
            Escopo::Perfil => false,
        };
        self.tela = match pagina {
            lateral::Pagina::Visao => Tela::Visao,
            lateral::Pagina::Quadro => Tela::Quadro,
            lateral::Pagina::Historico => Tela::Registro(registro::Aba::Historico),
            lateral::Pagina::Daily => Tela::Registro(registro::Aba::Daily),
            lateral::Pagina::Sprint => Tela::Registro(registro::Aba::Sprint),
        };
        self.abelha.resumo_aberto = false;
        // A Visão geral é sempre do workspace inteiro.
        let destino = if pagina == lateral::Pagina::Visao { self.escopo != Escopo::Workspace(ws) } else { !dentro };
        if destino {
            let tela = std::mem::replace(&mut self.tela, Tela::Quadro);
            self.mudar_escopo(Escopo::Workspace(ws));
            self.tela = tela;
        }
    }

    fn projeto_em_foco(&self) -> Option<&Projeto> {
        match self.escopo {
            Escopo::Projeto(id) => self.modelo.projetos.iter().find(|p| p.id == id),
            Escopo::Perfil | Escopo::Workspace(_) => None,
        }
    }

    /// Cada terminal recebe no ritmo que a tela precisa: tempo real só para o
    /// que está em foco, miniatura para os outros da tarefa, e o mínimo para
    /// quem só aparece como última linha num cartão.
    fn ajustar_ritmos(&self) {
        let (foco, tarefa) = match self.tela {
            // Fora da aba Terminal, o terminal em foco não aparece: ritmo de fundo.
            Tela::Tarefa { id, .. } if !self.na_aba(id, tarefa::Aba::Terminal) => (None, None),
            // Só com o plano na tela, também.
            Tela::Tarefa { id, foco } => (Some(foco).filter(|f| !self.planos.so_o_plano(*f)), self.modelo.tarefas.iter().find(|t| t.id == id)),
            _ => (None, None),
        };
        for (&i, t) in &self.terminais {
            let ms = if Some(i) == foco {
                TEMPO_REAL
            } else if self.mosaico && tarefa.is_some_and(|t| t.agentes.iter().any(|a| a.id == i)) {
                // No mosaico, os outros aparecem em miniatura; sem ele, só a
                // última linha na ficha.
                MINIATURA
            } else {
                SO_CARTAO
            };
            t.definir_intervalo(ms);
        }
    }

    /// Abre a tela de bancos (ou, se ela já está aberta e não foi um clique
    /// na barra lateral, volta para a tela de antes).
    fn alternar_banco(&mut self, pela_lateral: bool) {
        if matches!(self.tela, Tela::Banco) {
            if !pela_lateral {
                self.tela = self.tela_antes_do_banco.take().unwrap_or(Tela::Quadro);
            }
            return;
        }
        let antes = std::mem::replace(&mut self.tela, Tela::Banco);
        self.banco.marcar_aberta();
        self.tela_antes_do_banco = match antes {
            Tela::Entrada(_) => None,
            outra => Some(outra),
        };
    }

    /// Abre a confirmação de apagar o workspace, com o nome e quantos projetos.
    fn pedir_apagar_workspace(&mut self, ws: i64) {
        let projetos: Vec<&Projeto> = self.modelo.projetos.iter().filter(|p| p.workspace_id == ws).collect();
        let Some(nome) = projetos.first().map(|p| p.workspace.clone()) else {
            return;
        };
        self.dialogo = Some(Dialogo::ApagarWorkspace { id: ws, nome, projetos: projetos.len(), digitado: String::new(), erro: None });
    }

    /// O "‹" da tarefa: volta para a tela de onde ela foi aberta, no escopo
    /// de então; sem origem, para o quadro.
    fn voltar_de_tarefa(&mut self) {
        let Some(volta) = self.voltar_para.take() else {
            self.tela = Tela::Quadro;
            return;
        };
        if volta.escopo != self.escopo {
            self.mudar_escopo(volta.escopo);
        }
        self.tela = volta.tela.tela();
    }

    /// Abre a tarefa, com foco no agente pedido (ou no primeiro).
    fn abrir_tarefa(&mut self, id: i64, agente: Option<i64>) {
        let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == id) else {
            return;
        };
        // Sem agente pedido, o que está rodando; só então o primeiro.
        let foco = agente
            .filter(|a| t.agentes.iter().any(|x| x.id == *a))
            .or_else(|| t.agentes.iter().find(|a| a.ativo).map(|a| a.id))
            .or_else(|| t.agentes.first().map(|a| a.id))
            .unwrap_or(0);
        let projeto = t.projeto_id;
        // De uma tarefa para outra, o voltar continua sendo o de antes.
        let volta = match Destino::da_tela(&self.tela) {
            Some(tela) => Some(Volta { tela, escopo: self.escopo }),
            None => self.voltar_para,
        };
        if !self.escopo.contem(projeto, &self.modelo.projetos) {
            self.escopo = Escopo::Projeto(projeto);
            self.carregar_branches();
        }
        self.tela = Tela::Tarefa { id, foco };
        self.tarefa_na_tela = Some(id);
        self.aba = tarefa::Aba::Terminal;
        self.abelha.resumo_aberto = false;
        // O teclado vai para o terminal do agente, não para a caixa de mensagem.
        self.foco_pendente = (foco != 0).then_some(foco);
        self.compositor.focar = foco == 0;
        self.voltar_para = volta;
    }

    /// Ctrl+Shift+P: primeiro os erros que você não viu, depois quem espera
    /// você, do que espera há mais tempo; abre a tarefa no agente.
    fn proximo_que_precisa(&mut self) {
        let atual = match self.tela {
            Tela::Tarefa { foco, .. } => foco,
            _ => 0,
        };
        let mut candidatos: Vec<(u8, String, i64, i64)> = Vec::new();
        for t in self.modelo.tarefas.iter().filter(|t| self.escopo.contem(t.projeto_id, &self.modelo.projetos)) {
            for a in &t.agentes {
                match a.visual() {
                    // O pedido de consulta vence em minutos: vem antes de tudo.
                    EstadoVisual::PedeConsulta => candidatos.push((0, a.desde.clone(), t.id, a.id)),
                    EstadoVisual::Erro if !a.erro_visto => candidatos.push((1, String::new(), t.id, a.id)),
                    EstadoVisual::PedeAprovacao | EstadoVisual::SuaVez => candidatos.push((2, a.desde.clone(), t.id, a.id)),
                    _ => {}
                }
            }
        }
        candidatos.sort();
        let proximo = candidatos.iter().find(|c| c.3 != atual).or(candidatos.first());
        if let Some(&(_, _, tarefa, agente)) = proximo {
            self.abrir_tarefa(tarefa, Some(agente));
        }
    }

    /// Dá para criar tarefas: fora da demonstração, com o núcleo e um projeto.
    fn pode_criar(&self) -> bool {
        !self.demo && self.pode_mudar() && !self.modelo.projetos.is_empty()
    }

    /// "Nova conversa": uma conversa solta num projeto do recorte (o em
    /// foco, ou o primeiro), sem tarefa no quadro.
    fn nova_conversa(&mut self) {
        let todos: Vec<Projeto> = self.projetos_no_escopo().into_iter().cloned().collect();
        let projeto = self.projeto_em_foco().cloned().or_else(|| todos.first().cloned());
        if let Some(projeto) = projeto {
            let outros = if self.escopo.projeto().is_none() { todos } else { Vec::new() };
            self.dialogo = Some(Dialogo::NovaConversa(dialogos::NovaConversa::new(projeto, outros)));
        }
    }

    /// O "+" de um projeto na barra lateral: a tarefa nova já nele.
    fn nova_tarefa_no_projeto(&mut self, projeto: i64) {
        if let Some(p) = self.modelo.projetos.iter().find(|p| p.id == projeto).cloned() {
            let outros: Vec<Projeto> = self.modelo.projetos.iter().filter(|o| o.workspace_id == p.workspace_id).cloned().collect();
            self.dialogo = Some(Dialogo::NovaTarefa(dialogos::NovaTarefa::new(p, outros)));
        }
    }

    /// Abre o diálogo da tarefa nova; ela entra em `coluna` (o "+" de cada coluna).
    fn nova_tarefa(&mut self, coluna: Coluna) {
        // Em "Todos os projetos" e num workspace, o diálogo deixa escolher o projeto.
        let todos: Vec<Projeto> = self.projetos_no_escopo().into_iter().cloned().collect();
        let projeto = self.projeto_em_foco().cloned().or_else(|| todos.first().cloned());
        if let Some(projeto) = projeto {
            let outros = if self.escopo.projeto().is_none() { todos } else { Vec::new() };
            self.dialogo = Some(Dialogo::NovaTarefa(dialogos::NovaTarefa::new(projeto, outros).na_coluna(coluna)));
        }
    }

    /// "Reabrir" no Histórico: a tarefa volta para o Backlog.
    fn reabrir(&mut self, id: i64, ctx: &egui::Context, agora: f64) {
        if let Some(t) = self.modelo.tarefas.iter_mut().find(|t| t.id == id) {
            t.coluna = Coluna::Backlog;
            t.concluida_dia.clear();
            self.mover(id, Coluna::Backlog, ctx, agora);
            self.registro.reaberta(id);
        }
    }

    fn mover(&mut self, id: i64, coluna: Coluna, ctx: &egui::Context, agora: f64) {
        let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == id) else {
            return;
        };
        if self.demo {
            if coluna == Coluna::Concluido {
                self.abelha.concluiu(id, t.projeto_id, agora);
            }
            return;
        }
        // A tela já moveu o cartão; o evento do núcleo confirma (e comemora se concluiu).
        if let Err(e) = api::mover_tarefa(id, coluna.chave()) {
            self.erro(format!("Não consegui mover a tarefa: {e}"), agora);
            self.refazer_quadro(ctx);
        }
    }

    // Captura do terminal

    /// Pede a captura do terminal em foco: na primeira vez do perfil, depois do aviso de segredos.
    fn capturar(&mut self, agente: i64, tarefa: i64) {
        if self.demo || !self.pode_mudar() {
            return;
        }
        if self.perfil.as_ref().is_some_and(|p| p.aviso_captura) {
            self.dialogo = Some(Dialogo::Captura { agente, tarefa, nao_mostrar: false });
        } else {
            self.captura = Some(Captura::Agendada { agente, tarefa, quadros: 1 });
        }
    }

    /// Avança a captura: um quadro depois de pedida, manda a janela tirar a
    /// imagem; quando ela chega, recorta o terminal e envia ao núcleo numa thread.
    fn andar_captura(&mut self, ctx: &egui::Context) {
        match self.captura.take() {
            Some(Captura::Agendada { agente, tarefa, quadros }) if quadros > 0 => {
                self.captura = Some(Captura::Agendada { agente, tarefa, quadros: quadros - 1 });
                ctx.request_repaint();
            }
            Some(Captura::Agendada { agente, tarefa, .. }) => {
                if let Some(area) = self.terminais.get(&agente).and_then(|t| t.area()) {
                    self.captura = Some(Captura::Pedida { agente, tarefa, area, ppp: ctx.pixels_per_point() });
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(agente)));
                }
            }
            Some(Captura::Pedida { agente, tarefa, area, ppp }) => {
                let imagem = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, user_data, .. } if user_data.data.as_ref().and_then(|d| d.downcast_ref::<i64>()) == Some(&agente) => {
                            Some(image.clone())
                        }
                        _ => None,
                    })
                });
                let Some(imagem) = imagem else {
                    self.captura = Some(Captura::Pedida { agente, tarefa, area, ppp });
                    return;
                };
                let envio = self.capturas.0.clone();
                let acordar = ctx.clone();
                std::thread::spawn(move || {
                    let resultado = recortar_png(&imagem, area, ppp).and_then(|png| api::anexar(tarefa, "captura", Some(agente), &png));
                    let _ = envio.send(CapturaEnviada { tarefa, resultado });
                    acordar.request_repaint();
                });
                self.clarao = Some((agente, ctx.input(|i| i.time)));
            }
            None => {}
        }
    }

    fn receber_capturas(&mut self, agora: f64) {
        while let Ok(c) = self.capturas.1.try_recv() {
            let titulo = self.modelo.tarefas.iter().find(|t| t.id == c.tarefa).map(|t| t.titulo.clone()).unwrap_or_default();
            match c.resultado {
                Ok(anexo) => {
                    self.avisar_com(TipoAviso::Neutro, format!("Captura anexada a “{titulo}”"), "Desfazer", AcaoAviso::DesfazerCaptura(anexo.id), agora)
                }
                Err(e) => self.erro(format!("Não consegui capturar: {e}"), agora),
            }
        }
    }

    // Cenários da demonstração para testar a abelha sem esperar um erro de verdade.

    fn concluir_demo(&mut self, id: i64, agora: f64) {
        if let Some(i) = self.modelo.tarefas.iter().position(|t| t.id == id) {
            let mut t = self.modelo.tarefas.remove(i);
            t.coluna = Coluna::Concluido;
            t.motivo = None;
            self.abelha.concluiu(t.id, t.projeto_id, agora);
            self.modelo.tarefas.push(t);
        }
    }

    fn simular_erro(&mut self) {
        if let Some(t) = self.modelo.tarefas.iter_mut().find(|t| t.id == 103) {
            t.erro = Some("agente-6 parou: 3 testes falhando".into());
            t.erro_visto = false;
        }
        self.abelha.interromper_comemoracao();
    }

    fn simular_conclusao(&mut self, agora: f64) {
        let candidata =
            [Coluna::Revisao, Coluna::Backlog].into_iter().find_map(|c| self.modelo.tarefas.iter().find(|t| t.projeto_id == 1 && t.coluna == c).map(|t| t.id));
        if let Some(id) = candidata {
            self.concluir_demo(id, agora);
        }
    }

    fn simular_aprovacao(&mut self) {
        if let Some(t) = self.modelo.tarefas.iter_mut().find(|t| t.projeto_id == 3 && t.coluna == Coluna::Backlog) {
            t.coluna = Coluna::AguardandoVoce;
            t.motivo = Some("pede aprovação: merge na main".into());
        }
    }

    fn resolver_tudo(&mut self) {
        for t in &mut self.modelo.tarefas {
            t.erro = None;
            if t.coluna == Coluna::AguardandoVoce && t.id != 102 {
                t.coluna = Coluna::Backlog;
                t.motivo = None;
            }
        }
    }

    // Partes da tela

    /// Faixa no topo quando o núcleo está fora: o quadro continua visível, mas
    /// nada é pedido até ele voltar.
    /// Diz se a faixa apareceu (ela ocupa o alto do cartão).
    fn faixa_nucleo(&mut self, ui: &mut egui::Ui) -> bool {
        let p = cores();
        let (texto, cor) = match (self.conexao, &self.problema_nucleo) {
            (Conexao::Antigo, _) => {
                ("O núcleo em execução é de uma versão anterior. Rode este comando e abra a Colmeia de novo (os agentes abertos são encerrados):", p.erro)
            }
            (Conexao::Fora, _) => ("Núcleo desconectado. Tentando reconectar…", p.alerta),
            (_, Some(_)) => ("", p.erro),
            _ => return false,
        };
        let mut texto = if texto.is_empty() { self.problema_nucleo.clone().unwrap_or_default() } else { texto.to_string() };
        // Com uma lousa na tela, a faixa dela não aparece: o aviso vem aqui.
        let lousa_na_tela = match self.tela {
            Tela::Lousa(_) => true,
            Tela::Tarefa { id, .. } => self.na_aba(id, tarefa::Aba::Lousa),
            _ => false,
        };
        if self.conexao == Conexao::Fora && lousa_na_tela {
            texto.push_str(" · a lousa está só para leitura");
        }
        // Opaco: uma cor translúcida aqui se misturaria com o preto da janela.
        let fundo = tema::fundo_tingido(p, cor, tema::claro());
        let mut tentar = false;
        // No alto do cartão, com os cantos de cima dele.
        let m = tema::MARGEM_MOLDURA as i8;
        let raio = tema::RAIO_MOLDURA;
        // Com o painel da barra lateral aberto, o canto esquerdo encosta nele: reto.
        let nw = if self.lateral.painel_visivel(ui.ctx()) { 0 } else { raio };
        let moldura = egui::Frame::new()
            .fill(fundo)
            .inner_margin(egui::Margin::symmetric(20, 6))
            .outer_margin(egui::Margin { left: 0, right: m, top: m, bottom: 0 })
            .corner_radius(egui::CornerRadius { nw, ne: raio, sw: 0, se: 0 });
        egui::Panel::top("faixa-nucleo").show_separator_line(false).frame(moldura).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, cor);
                ui.label(RichText::new(texto).color(p.texto).size(13.5));
                if self.conexao == Conexao::Antigo {
                    tema::etiqueta_ui(ui, "colmeia-nucleo --encerrar", egui::FontId::monospace(12.0), p.texto);
                }
                if self.conexao == Conexao::Fora {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        tentar =
                            tema::botao_secundario(ui, "Tentar agora").on_hover_text("Reconecta e, se o núcleo não estiver rodando, inicia de novo").clicked();
                    });
                }
            });
        });
        if tentar && let Some(o) = &self.ouvinte {
            o.tentar_agora();
        }
        true
    }

    fn topo(&mut self, ui: &mut egui::Ui, agora: f64, resumo: quadro::Resumo) {
        let p = cores();
        // A Visão geral tem o próprio cabeçalho; as páginas do workspace
        // ganham o título grande, com o caminho embaixo.
        if matches!(self.tela, Tela::Visao) {
            return;
        }
        let titulo = match self.tela {
            Tela::Quadro => Some("Quadro"),
            Tela::Conversas => Some("Conversas"),
            Tela::Registro(registro::Aba::Historico) => Some("Histórico"),
            Tela::Registro(registro::Aba::Daily) => Some("Daily"),
            Tela::Registro(registro::Aba::Sprint) => Some("Sprint"),
            _ => None,
        };
        if let Some(titulo) = titulo.filter(|_| !self.demo) {
            ui.label(texto_forte(titulo, 24.0).color(p.texto));
        }
        // O caminho é clicável: o perfil e o workspace (e o projeto, dentro
        // de uma tarefa) fecham a tela atual e abrem o quadro deles.
        let mut ir: Option<Escopo> = None;
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            let perfil = self.perfil.as_ref().map(|p| p.nome.clone()).unwrap_or_default();
            let workspace_da_lousa = match self.tela {
                Tela::Lousa(ws) | Tela::Conhecimento(ws) | Tela::Rotinas(ws) | Tela::Arquivos(ws) => {
                    self.modelo.projetos.iter().find(|p| p.workspace_id == ws).map(|p| p.workspace.clone())
                }
                _ => None,
            };
            let fps = format!("{} FPS", self.fps);
            let medir = |ui: &mut egui::Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(&fps).color(p.suave).size(11.5)));
            };
            if matches!(self.tela, Tela::Banco) {
                if migalha(ui, &perfil) {
                    ir = Some(Escopo::Perfil);
                }
                match self.banco.nome_escolhida() {
                    // A conexão do console na trilha: onde o Ctrl+Enter vai rodar.
                    Some(nome) => {
                        ui.label(RichText::new("Bancos de dados  ›").color(p.suave));
                        ui.label(texto_forte(nome, 15.0).color(p.texto));
                    }
                    None => {
                        ui.label(texto_forte("Bancos de dados", 15.0).color(p.texto));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tema::botao_secundario(ui, "Nova conexão").clicked() {
                        self.banco.nova_conexao("postgres");
                    }
                    if self.mostrar_fps {
                        ui.add_space(12.0);
                        ui.label(RichText::new(&fps).color(p.suave).size(11.5));
                    }
                });
                return;
            }
            if let Some(ws) = workspace_da_lousa {
                if migalha(ui, &perfil) {
                    ir = Some(Escopo::Perfil);
                }
                if migalha(ui, &ws)
                    && let Tela::Lousa(id) | Tela::Conhecimento(id) | Tela::Rotinas(id) | Tela::Arquivos(id) = self.tela
                {
                    ir = Some(Escopo::Workspace(id));
                }
                let pagina = match self.tela {
                    Tela::Conhecimento(_) => "Conhecimento",
                    Tela::Rotinas(_) => "Rotinas",
                    Tela::Arquivos(_) => "Arquivos",
                    _ => "Lousa",
                };
                ui.label(texto_forte(pagina, 15.0).color(p.texto));
                if self.mostrar_fps {
                    medir(ui);
                }
                return;
            }
            let workspace = match self.escopo {
                Escopo::Workspace(w) => {
                    let projetos: Vec<&Projeto> = self.modelo.projetos.iter().filter(|p| p.workspace_id == w).collect();
                    projetos.first().map(|p| (p.workspace.clone(), projetos.len()))
                }
                _ => None,
            };
            // Dentro de uma tarefa, o caminho é sempre o da própria tarefa
            // (perfil › workspace › projeto), seja qual for o escopo de onde se veio.
            let projeto_da_tarefa = match self.tela {
                Tela::Tarefa { id, .. } => {
                    self.modelo.tarefas.iter().find(|t| t.id == id).and_then(|t| self.modelo.projetos.iter().find(|p| p.id == t.projeto_id))
                }
                _ => None,
            };
            let workspace = if projeto_da_tarefa.is_some() { None } else { workspace };
            match (projeto_da_tarefa.or(self.projeto_em_foco()), workspace) {
                (None, Some((nome, n))) => {
                    if migalha(ui, &perfil) {
                        ir = Some(Escopo::Perfil);
                    }
                    ui.label(texto_forte(&nome, 15.0).color(p.texto));
                    ui.label(RichText::new(if n == 1 { "1 projeto".to_string() } else { format!("{n} projetos") }).color(p.suave));
                }
                (None, None) => {
                    ui.label(texto_forte(&perfil, 15.0).color(p.texto));
                    ui.label(RichText::new("todos os projetos").color(p.suave));
                }
                (Some(projeto), _) => {
                    if migalha(ui, &perfil) {
                        ir = Some(Escopo::Perfil);
                    }
                    if migalha(ui, &projeto.workspace) && projeto.workspace_id != 0 {
                        ir = Some(Escopo::Workspace(projeto.workspace_id));
                    }
                    // Dentro de uma tarefa, o nome do projeto volta ao quadro dele.
                    if projeto_da_tarefa.is_some() {
                        let r = ui
                            .add(egui::Label::new(texto_forte(&projeto.nome, 15.0).color(p.texto)).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Voltar ao quadro do projeto");
                        if r.clicked() {
                            ir = Some(Escopo::Projeto(projeto.id));
                        }
                    } else {
                        ui.label(texto_forte(&projeto.nome, 15.0).color(p.texto));
                    }
                }
            }
            // O resumo do quadro ao lado do nome: o clique destaca as tarefas dele.
            // Na demonstração, este lado tem os controles de teste: o resumo vai para a barra.
            if matches!(self.tela, Tela::Quadro) && !self.demo {
                ui.add_space(8.0);
                quadro::mostrar_resumo(ui, resumo, &mut self.quadro.foco);
            }
            if !self.demo {
                if self.mostrar_fps {
                    medir(ui);
                }
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Modo demonstração: cargas de teste e cenários simulados para a abelha.
                let modos = ["parada", "leve", "pesada"];
                let atual = modos.iter().position(|m| *m == self.carga).unwrap_or(0);
                if let Some(i) = tema::segmentado(ui, &["Parado", "Carga leve", "Carga pesada"], atual) {
                    self.carga = modos[i];
                    pedir_carga(modos[i]);
                }
                ui.add_space(8.0);
                let resposta = tema::chip(ui, "Simular", "", false);
                egui::Popup::menu(&resposta).show(|ui| {
                    ui.set_min_width(280.0);
                    if tema::opcao_menu(ui, "Erro no api-pedidos", false) {
                        self.simular_erro();
                        ui.close();
                    }
                    if tema::opcao_menu(ui, "Tarefa concluída no loja-web", false) {
                        self.simular_conclusao(agora);
                        ui.close();
                    }
                    if tema::opcao_menu(ui, "Os dois ao mesmo tempo", false) {
                        self.simular_erro();
                        self.simular_conclusao(agora);
                        ui.close();
                    }
                    if tema::opcao_menu(ui, "Pedido de aprovação no estudos-rust", false) {
                        self.simular_aprovacao();
                        ui.close();
                    }
                    if tema::opcao_menu(ui, "Resolver tudo", false) {
                        self.resolver_tudo();
                        ui.close();
                    }
                });
                ui.add_space(12.0);
                ui.label(RichText::new(format!("{} FPS · {} recebidos", self.fps, formatar_vazao(self.vazao))).color(p.suave).size(11.5));
            });
        });
        if let Some(escopo) = ir {
            // Da lousa e dos bancos volta ao quadro; o registro só troca o escopo.
            if matches!(self.tela, Tela::Lousa(_) | Tela::Conhecimento(_) | Tela::Rotinas(_) | Tela::Arquivos(_) | Tela::Banco) {
                self.tela = Tela::Quadro;
            }
            self.mudar_escopo(escopo);
        }
    }

    /// Barra acima do quadro e do registro: a troca entre as quatro páginas e
    /// os filtros à esquerda; à direita, "Nova tarefa" no quadro e
    /// "Apresentar" e "Copiar texto" na daily e na sprint.
    fn barra(&mut self, ui: &mut egui::Ui, agora: f64, resumo: quadro::Resumo) {
        // Pasta sem git não tem branches para filtrar.
        let sem_branches = self.projeto_em_foco().is_some_and(|p| p.sem_git);
        let aba = match self.tela {
            Tela::Registro(aba) => Some(aba),
            _ => None,
        };
        let mut avisar = None;
        let mut avisar_play = None;
        let mut apresentar = false;
        let mut slides = false;
        let mut mudar_tempo = None;
        let mut mudar_montador = None;
        let mut mudar_datas = false;
        let mut alternar_lousa = false;
        let mut barra_arranjo: Option<ArranjoBarra> = None;
        // Com o painel aberto, as páginas ficam no menu dele: a barra mostra
        // só os filtros e as ações da página.
        let com_abas = !self.lateral.painel_visivel(ui.ctx());
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            if !self.demo {
                if com_abas {
                let atual = match self.tela {
                    Tela::Conversas => 1,
                    Tela::Registro(registro::Aba::Historico) => 2,
                    Tela::Registro(registro::Aba::Daily) => 3,
                    Tela::Registro(registro::Aba::Sprint) => 4,
                    _ => 0,
                };
                // O número do Quadro é o que espera você, em âmbar.
                let abas = [
                    tema::Aba { icone: tema::Icone::Grade, nome: "Quadro", numero: (resumo.espera > 0).then_some((resumo.espera, true)), ponto: None },
                    tema::Aba { icone: tema::Icone::Conversa, nome: "Conversas", numero: None, ponto: None },
                    tema::Aba { icone: tema::Icone::Relogio, nome: "Histórico", numero: None, ponto: None },
                    tema::Aba { icone: tema::Icone::Apresentar, nome: "Daily", numero: None, ponto: None },
                    tema::Aba { icone: tema::Icone::Calendario, nome: "Sprint", numero: None, ponto: None },
                ];
                let direita = ui.max_rect().right();
                let largura_antes = ui.cursor().min.x;
                if let Some(i) = tema::abas(ui, &abas, atual, direita) {
                    self.tela = match i {
                        1 => Tela::Conversas,
                        2 => Tela::Registro(registro::Aba::Historico),
                        3 => Tela::Registro(registro::Aba::Daily),
                        4 => Tela::Registro(registro::Aba::Sprint),
                        _ => Tela::Quadro,
                    };
                }
                // Dica sobre a troca inteira.
                let area = egui::Rect::from_min_max(egui::pos2(largura_antes, ui.min_rect().top()), ui.min_rect().max);
                ui.interact(area, ui.id().with("dica-troca"), egui::Sense::hover())
                    .on_hover_text("Quadro, conversas, histórico (Ctrl+Shift+L), daily (Ctrl+Shift+D) e sprint");
                ui.add_space(12.0);
                }
                if let Some(aba) = aba {
                    // O grupo da direita é medido antes: o chip "Ver" fica com o
                    // que sobra (cortado até um mínimo) e nada vai por cima dele.
                    let valor = self.valor_ver();
                    let natural = tema::largura_chip(ui, "Ver", &valor);
                    let livre = ui.available_width() - 8.0;
                    let arranjo = self.arranjo_barra(ui, aba, livre, natural);
                    // Um chip curto ("Ver: loja") já é menor que o mínimo: fica no natural.
                    let maximo = (livre - arranjo.largura).clamp(CHIP_VER_MINIMO.min(natural), natural);
                    self.chip_ver(ui, maximo);
                    barra_arranjo = Some(arranjo);
                }
            }
            if aba.is_none() {
                let valor = self.filtro.clone().unwrap_or_else(|| "todas".into());
                let resposta = if sem_branches { None } else { Some(tema::chip(ui, "Branch", &valor, self.filtro.is_some())) };
                if let Some(resposta) = resposta {
                    egui::Popup::menu(&resposta).show(|ui| {
                        ui.set_min_width(240.0);
                        if tema::opcao_menu(ui, "todas", self.filtro.is_none()) {
                            self.filtro = None;
                            ui.close();
                        }
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            // Pasta sem git (em "Todos os projetos") não tem branch: nada de item vazio.
                            for b in self.branches.iter().filter(|b| !b.trim().is_empty()) {
                                if tema::opcao_menu(ui, b, self.filtro.as_deref() == Some(b)) {
                                    self.filtro = Some(b.clone());
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            }
            if self.demo {
                let quantidade = self.modelo.tarefas.len().to_string();
                let resposta = tema::chip(ui, "Cartões", &quantidade, false);
                egui::Popup::menu(&resposta).show(|ui| {
                    ui.set_min_width(200.0);
                    for n in [50, 500] {
                        if tema::opcao_menu(ui, &format!("{n} cartões"), self.modelo.tarefas.len() == n) {
                            self.modelo.tarefas = dados::gerar_demo(n);
                            ui.close();
                        }
                    }
                });
                ui.add_space(8.0);
                quadro::mostrar_resumo(ui, resumo, &mut self.quadro.foco);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tempo = self.perfil.as_ref().is_some_and(|p| p.tempo_agentes);
                let pode = self.pode_mudar();
                let dica_tempo = if pode {
                    "Quanto tempo os agentes trabalharam e quanto esperaram você. Fica salvo neste perfil e vale para a daily, a sprint, o histórico, a apresentação e o texto copiado."
                } else {
                    "Sem conexão com o núcleo"
                };
                let arranjo = barra_arranjo.unwrap_or_default();
                match aba {
                    Some(registro::Aba::Historico) => {
                        if let Some(rotulo) = arranjo.caixa {
                            let mut marcada = tempo;
                            if tema::caixa_marcar_com(ui, rotulo, &mut marcada, pode).on_hover_text(dica_tempo).changed() {
                                mudar_tempo = Some(marcada);
                            }
                        } else {
                            let mais = tema::botao_icone(ui, tema::Icone::Mais, 32.0);
                            let aberto = egui::Popup::is_id_open(ui.ctx(), egui::Id::new("menu-registro"));
                            let mais = if aberto { mais } else { mais.on_hover_text("Mais opções do histórico") };
                            egui::Popup::menu(&mais).id(egui::Id::new("menu-registro")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                                ui.set_min_width(240.0);
                                if opcao_tempo(ui, tempo, pode) {
                                    mudar_tempo = Some(!tempo);
                                    ui.close();
                                }
                            });
                        }
                    }
                    Some(aba) => {
                        // "Apresentar" sempre no mesmo lugar, na ponta: o "⋯" fica
                        // à esquerda dos outros e não o empurra. Sem trabalho no
                        // período, ele não aparece (nada de botão inativo). Logo
                        // depois de desligar o tempo, ficam inativos até a
                        // resposta sem ele chegar.
                        let atualizando = self.registro.atualizando();
                        let texto = self.registro.texto(aba);
                        if atualizando {
                            tema::botao_principal(ui, "Apresentar", false).on_hover_text("Atualizando…");
                            if arranjo.copiar {
                                ui.add_space(8.0);
                                tema::botao_secundario_com(ui, "Copiar texto", false).on_hover_text("Atualizando…");
                            }
                        } else {
                            if self.registro.deck(aba).is_some() {
                                apresentar = tema::botao_principal(ui, "Apresentar", true).on_hover_text("F5").clicked();
                                ui.add_space(8.0);
                            }
                            // A lousa da reunião no lugar da página (e a página de volta).
                            let aberta = self.registro.lousa_da_reuniao.is_some();
                            let rotulo = if aberta { "Página" } else { "Lousa da reunião" };
                            let dica = if aberta { "Volta para a lista" } else { "O quadro da reunião: uma coluna por tarefa, montada pela Colmeia" };
                            if tema::botao_secundario_com(ui, rotulo, pode).on_hover_text(dica).clicked() {
                                alternar_lousa = true;
                            }
                            ui.add_space(8.0);
                            if arranjo.copiar
                                && let Some(texto) = &texto
                                && tema::botao_secundario_com(ui, "Copiar texto", pode).clicked()
                            {
                                ui.ctx().copy_text(texto.clone());
                                avisar = Some("Copiado");
                            }
                        }
                        // A caixa do tempo fica na barra quando cabe; senão é o
                        // primeiro item do "⋯". O "⋯" aparece sempre: o montador
                        // da reunião mora nele.
                        if arranjo.mais || true {
                            ui.add_space(8.0);
                            let mais = tema::botao_icone(ui, tema::Icone::Mais, 32.0);
                            let aberto = egui::Popup::is_id_open(ui.ctx(), egui::Id::new("menu-registro"));
                            let rotulo = if aba == registro::Aba::Sprint { "Mais opções da sprint" } else { "Mais opções da daily" };
                            let mais = if aberto { mais } else { mais.on_hover_text(rotulo) };
                            // Id fixo e fechar só com clique fora: o clique no item
                            // é lido antes de o menu fechar (o menu fecha pelo ui.close()).
                            egui::Popup::menu(&mais).id(egui::Id::new("menu-registro")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(
                                |ui| {
                                    ui.set_min_width(240.0);
                                    if arranjo.caixa.is_none() && opcao_tempo(ui, tempo, pode) {
                                        mudar_tempo = Some(!tempo);
                                        ui.close();
                                    }
                                    let montador = self.perfil.as_ref().is_some_and(|p| p.montador);
                                    let r = if pode {
                                        tema::opcao_menu(ui, "Montar a reunião com IA", montador)
                                    } else {
                                        tema::opcao_menu_com(ui, "Montar a reunião com IA", Some(if montador { "ligado" } else { "desligado" }), false)
                                    };
                                    if r {
                                        mudar_montador = Some(!montador);
                                        ui.close();
                                    }
                                    if tema::opcao_menu(ui, "Mostrar as datas das tarefas", self.registro.mostrar_datas) {
                                        mudar_datas = true;
                                        ui.close();
                                    }
                                    if tema::opcao_menu_com(ui, "Apresentar em slides", Some("Shift+F5"), self.registro.deck(aba).is_some() && !atualizando) {
                                        slides = true;
                                        ui.close();
                                    }
                                    linha_do_menu(ui);
                                    if !arranjo.copiar {
                                        if arranjo.caixa.is_none() {
                                            linha_do_menu(ui);
                                        }
                                        let tem = texto.is_some() && !atualizando && pode;
                                        if tema::opcao_menu_com(ui, "Copiar texto", None, tem) {
                                            if let Some(t) = &texto {
                                                ui.ctx().copy_text(t.clone());
                                                avisar = Some("Copiado");
                                            }
                                            ui.close();
                                        }
                                    }
                                    if aba == registro::Aba::Sprint {
                                        if arranjo.caixa.is_none() || !arranjo.copiar {
                                            linha_do_menu(ui);
                                        }
                                        let tem = self.registro.markdown().is_some() && pode;
                                        let copiar = tema::opcao_menu_com(ui, "Copiar em Markdown", None, tem);
                                        if copiar {
                                            if let Some(md) = self.registro.markdown() {
                                                ui.ctx().copy_text(md);
                                                avisar = Some("Copiado em Markdown");
                                            }
                                            ui.close();
                                        }
                                        if tema::opcao_menu_com(ui, "Salvar…", Some("Ctrl+S"), tem) {
                                            self.registro.salvar_sprint(ui.ctx());
                                            ui.close();
                                        }
                                    }
                                },
                            );
                        }
                        if let Some(rotulo) = arranjo.caixa {
                            ui.add_space(20.0);
                            let mut marcada = tempo;
                            if tema::caixa_marcar_com(ui, rotulo, &mut marcada, pode).on_hover_text(dica_tempo).changed() {
                                mudar_tempo = Some(marcada);
                            }
                        }
                    }
                    None => {
                        let resposta = tema::botao_principal(ui, "+ Nova tarefa", self.pode_criar());
                        let resposta = if !self.pode_mudar() { resposta.on_hover_text("Indisponível sem o núcleo") } else { resposta };
                        if resposta.clicked() {
                            self.nova_tarefa(Coluna::Backlog);
                        }
                        // O Play do projeto em foco (num workspace ou em todos, não há um só),
                        // à esquerda do "+ Nova tarefa".
                        if !self.demo
                            && let Some(projeto) = self.projeto_em_foco().map(|p| p.id)
                        {
                            ui.add_space(8.0);
                            let bytes = self.bytes.clone();
                            let (nome, outros) = tarefa::outros_do_workspace(&self.modelo.projetos, projeto);
                            if let Some((tipo, texto)) = self.play.botao(ui, &bytes, projeto, &nome, 0, self.pode_mudar(), &outros) {
                                avisar_play = Some((tipo, texto));
                            }
                        }
                    }
                }
            });
        });
        ui.add_space(10.0);
        if let Some(mostrar) = mudar_tempo {
            self.mudar_tempo(ui.ctx(), mostrar);
        }
        if mudar_datas {
            self.registro.alternar_datas();
        }
        if let Some(ligado) = mudar_montador {
            self.mudar_montador(ui.ctx(), ligado);
        }
        if alternar_lousa && let Some(aba) = aba {
            let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
            self.registro.alternar_lousa_da_reuniao(aba, perfil, &sistema::hoje());
        }
        if let Some(texto) = avisar {
            self.avisar(TipoAviso::Neutro, texto, agora);
        }
        if let Some((tipo, texto)) = avisar_play {
            self.avisar(tipo, &texto, agora);
        }
        if slides {
            self.apresentar(ui.ctx(), Inicio::Capa, true);
        }
        if apresentar && let Some(aba) = aba {
            self.apresentar_leitor(ui.ctx(), aba);
        }
    }

    /// O chip "Ver" da barra do registro: de quais projetos ver (o perfil,
    /// um workspace ou um projeto). Muda o mesmo escopo da barra lateral.
    /// Mede as peças do grupo da direita e escolhe o arranjo da barra.
    fn arranjo_barra(&self, ui: &egui::Ui, aba: registro::Aba, livre: f32, chip: f32) -> ArranjoBarra {
        let medir = |t: &str, fonte: egui::FontId| ui.painter().layout_no_wrap(t.to_owned(), fonte, p_texto()).size().x;
        let espaco = ui.spacing().item_spacing.x;
        let pecas = PecasBarra {
            // "Apresentar" e, ao lado, "Lousa da reunião" (ou "Página").
            apresentar: medir("Apresentar", tema::forte(13.5))
                + 32.0
                + 8.0
                + espaco * 2.0
                + medir("Lousa da reunião", egui::FontId::proportional(13.0))
                + 28.0
                + 8.0
                + espaco * 2.0,
            copiar: medir("Copiar texto", egui::FontId::proportional(13.0)) + 28.0 + 8.0 + espaco * 2.0,
            mais: 32.0 + 8.0 + espaco * 2.0,
            caixa: medir("Mostrar tempo dos agentes", egui::FontId::proportional(13.5)) + 24.0 + 20.0 + espaco * 2.0,
            caixa_curta: medir("Tempo dos agentes", egui::FontId::proportional(13.5)) + 24.0 + 20.0 + espaco * 2.0,
        };
        let atualizando = self.registro.atualizando();
        let tem_apresentar = atualizando || self.registro.deck(aba).is_some();
        let tem_copiar = atualizando || self.registro.texto(aba).is_some();
        arranjar_barra(aba == registro::Aba::Historico, aba == registro::Aba::Sprint, tem_apresentar, tem_copiar, pecas, livre, chip)
    }

    /// O que o chip "Ver" diz: "todos os projetos", o workspace ou o projeto
    /// (com o workspace na frente quando o nome se repete).
    fn valor_ver(&self) -> String {
        let projetos = &self.modelo.projetos;
        let repetido = |nome: &str| projetos.iter().filter(|p| p.nome == nome).count() > 1;
        match self.escopo {
            Escopo::Perfil => "todos os projetos".to_string(),
            Escopo::Workspace(w) => projetos.iter().find(|p| p.workspace_id == w).map_or_else(|| "workspace".into(), |p| p.workspace.clone()),
            Escopo::Projeto(id) => match projetos.iter().find(|p| p.id == id) {
                Some(p) if repetido(&p.nome) => format!("{} › {}", p.workspace, p.nome),
                Some(p) => p.nome.clone(),
                None => "projeto".into(),
            },
        }
    }

    fn chip_ver(&mut self, ui: &mut egui::Ui, maximo: f32) {
        let projetos = &self.modelo.projetos;
        // Os workspaces na ordem da lateral, com os projetos de cada um.
        let mut workspaces: Vec<(i64, &str, Vec<&Projeto>)> = Vec::new();
        for p in projetos {
            match workspaces.last_mut() {
                Some((id, _, lista)) if *id == p.workspace_id => lista.push(p),
                _ => workspaces.push((p.workspace_id, &p.workspace, vec![p])),
            }
        }
        let valor = self.valor_ver();
        let id_menu = egui::Id::new("menu-ver");
        let resposta = tema::chip_com_largura(ui, "Ver", &valor, self.escopo != Escopo::Perfil, maximo);
        let resposta = if egui::Popup::is_id_open(ui.ctx(), id_menu) {
            resposta
        } else {
            resposta.on_hover_text(format!("Ver: {valor}. De quais projetos ver: o perfil, um workspace ou um projeto. Muda também a barra lateral."))
        };
        let mut escolha = None;
        let varios_workspaces = workspaces.len() > 1;
        // O menu vai até a borda de baixo da janela (menos uma margem); se
        // ainda não couber, a barra de rolagem sólida fica sempre à vista e
        // as linhas param antes dela.
        let altura_menu = (ui.ctx().content_rect().bottom() - resposta.rect.bottom() - 40.0).max(160.0);
        egui::Popup::menu(&resposta).id(id_menu).show(|ui| {
            ui.set_min_width(260.0);
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            ui.spacing_mut().scroll.bar_width = 6.0;
            egui::ScrollArea::vertical().max_height(altura_menu).show(ui, |ui| {
                // A largura final já vale na primeira linha (a bolinha do marcado fica no mesmo x).
                ui.set_min_width(ui.available_width().clamp(240.0, 260.0));
                let n = projetos.len();
                if tema::opcao_menu_arvore(ui, "Todos os projetos", Some(&format!("· {n}")), 0, self.escopo == Escopo::Perfil) {
                    escolha = Some(Escopo::Perfil);
                }
                linha_do_menu(ui);
                for (ws, nome, lista) in &workspaces {
                    let nivel = if varios_workspaces && *ws != 0 {
                        let detalhe = if lista.len() == 1 { "· 1 projeto".to_string() } else { format!("· {} projetos", lista.len()) };
                        if tema::opcao_menu_arvore(ui, nome, Some(&detalhe), 0, self.escopo == Escopo::Workspace(*ws)) {
                            escolha = Some(Escopo::Workspace(*ws));
                        }
                        1
                    } else {
                        0
                    };
                    for p in lista {
                        if tema::opcao_menu_arvore(ui, &p.nome, None, nivel, self.escopo == Escopo::Projeto(p.id)) {
                            escolha = Some(Escopo::Projeto(p.id));
                        }
                    }
                }
            });
        });
        if let Some(e) = escolha {
            egui::Popup::close_id(ui.ctx(), id_menu);
            if e != self.escopo {
                self.mudar_escopo(e);
            }
        }
        ui.add_space(8.0);
    }

    /// Liga ou desliga o tempo dos agentes: muda aqui na hora (o registro
    /// esconde na hora ao desligar) e grava no núcleo numa thread. Se o núcleo
    /// recusar, a caixa volta como estava e um aviso diz por quê.
    fn mudar_tempo(&mut self, ctx: &egui::Context, mostrar: bool) {
        let Some(perfil) = self.perfil.as_mut() else { return };
        if perfil.tempo_agentes == mostrar {
            return;
        }
        let antes = perfil.tempo_agentes;
        perfil.tempo_agentes = mostrar;
        let (envio, recebe) = mpsc::channel();
        let (id, ctx) = (perfil.id, ctx.clone());
        std::thread::spawn(move || {
            let _ = envio.send(api::definir_tempo_agentes(id, mostrar));
            ctx.request_repaint();
        });
        // Um pedido anterior ainda sem resposta fica com o valor de antes dele.
        let antes = self.tempo_pendente.take().map_or(antes, |(a, _)| a);
        self.tempo_pendente = Some((antes, recebe));
    }

    /// Liga ou desliga o montador da reunião com IA: muda aqui na hora e
    /// grava no núcleo numa thread (o evento confirma; um erro avisa).
    fn mudar_montador(&mut self, ctx: &egui::Context, ligado: bool) {
        let Some(perfil) = self.perfil.as_mut() else { return };
        if perfil.montador == ligado {
            return;
        }
        perfil.montador = ligado;
        let (id, ctx) = (perfil.id, ctx.clone());
        std::thread::spawn(move || {
            let _ = api::definir_montador(id, ligado);
            ctx.request_repaint();
        });
    }

    /// O ditado ligou ou desligou (aqui, em outra tela ou no fim do download).
    /// Desligado, o programa da voz fecha na hora e o modelo sai da memória.
    fn ditado_mudou(&mut self, ligado: bool) {
        if let Some(Dialogo::Ditado(d)) = &mut self.dialogo {
            d.ligado = ligado;
            if ligado && let Ok(m) = api::estado_voz() {
                d.modelos.base = m;
            }
        }
        if !ligado {
            self.ditado.desligar();
        }
    }

    /// O texto transcrito entra na caixa (nunca é enviado sozinho); os erros
    /// viram aviso. Saindo da tarefa com o microfone aberto, ele fecha sem
    /// transcrever.
    fn receber_ditado(&mut self, agora: f64) {
        for saida in self.ditado.receber() {
            match saida {
                voz::Saida::Texto(texto) => self.compositor.ditar(&texto),
                voz::Saida::Erro(e) => self.avisar(TipoAviso::Erro, e, agora),
            }
        }
        let na_tarefa = matches!(self.tela, Tela::Tarefa { id, .. } if id == self.ditado.tarefa);
        if self.ditado.estado().ouvindo() && (!na_tarefa || self.dialogo.is_some()) {
            self.ditado.cancelar();
        }
    }

    /// Os comandos falados: o atalho (fora dos diálogos), as respostas e a
    /// tarefa que a resposta pede para abrir.
    fn receber_falada(&mut self, ctx: &egui::Context, agora: f64) {
        if self.falada.ouve() && self.dialogo.is_none() && ctx.input_mut(|i| falada::Falada::tirar_atalho(&mut i.events)) {
            self.abelha.resumo_aberto = false;
            self.falada.alternar();
        }
        for pedido in self.falada.receber(agora) {
            match pedido {
                falada::Pedido::AbrirTarefa(t) => self.abrir_tarefa(t, None),
                falada::Pedido::Responder { tarefa, agente } => {
                    self.abrir_tarefa(tarefa, Some(agente));
                    self.ditar_na_tarefa(tarefa, ctx);
                }
            }
        }
    }

    /// "Responder" pela voz: o ditado liga na caixa da tarefa aberta (com o
    /// ditado desligado no perfil, a tarefa só abre).
    fn ditar_na_tarefa(&mut self, tarefa: i64, ctx: &egui::Context) {
        if self.perfil.as_ref().is_some_and(|p| p.ditado) && !self.ditado.estado().ouvindo() {
            self.alternar_ditado(tarefa, false, ctx);
        }
    }

    /// O microfone da caixa (o clique ou o atalho): abre ou fecha.
    /// O microfone da caixa de mensagem. Com o ditado desligado: se o modelo
    /// já está no computador, liga e já ouve; senão abre só a pergunta do
    /// download do ditado (que liga sozinho quando termina).
    fn microfone(&mut self, tarefa: i64, ctx: &egui::Context, agora: f64) {
        let Some(perfil) = self.perfil.as_ref() else { return };
        if perfil.ditado {
            return self.alternar_ditado(tarefa, false, ctx);
        }
        let id = perfil.id;
        let preferido = perfil.voz.voz_modelo.clone();
        let pronto = api::estado_voz().is_ok_and(|m| m.estado == "pronto");
        if !pronto {
            self.dialogo = Some(Dialogo::Ditado(dialogos::AjustesDitado::new(false, &preferido)));
            return;
        }
        if let Err(e) = api::definir_ditado(id, true) {
            return self.erro(format!("Não consegui ligar o ditado: {e}"), agora);
        }
        if let Some(p) = self.perfil.as_mut() {
            p.ditado = true;
        }
        self.alternar_ditado(tarefa, false, ctx);
    }

    fn alternar_ditado(&mut self, tarefa: i64, pelo_atalho: bool, ctx: &egui::Context) {
        if self.ditado.estado().ouvindo() {
            self.ditado.parar();
        } else if let Some(perfil) = self.perfil.as_ref().map(|p| p.id)
            && let Err(e) = self.ditado.ouvir(ctx, perfil, tarefa, pelo_atalho)
        {
            let agora = ctx.input(|i| i.time);
            self.avisar(TipoAviso::Erro, e, agora);
        }
    }

    /// A resposta do núcleo à opção do tempo: em erro, desfaz e avisa.
    fn receber_tempo(&mut self, agora: f64) {
        let Some((antes, recebe)) = &self.tempo_pendente else { return };
        let resultado = match recebe.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("sem resposta do núcleo".into()),
        };
        let antes = *antes;
        self.tempo_pendente = None;
        if let Err(e) = resultado {
            if let Some(p) = self.perfil.as_mut() {
                p.tempo_agentes = antes;
            }
            self.avisar(TipoAviso::Erro, format!("Não consegui salvar a opção do tempo: {e}"), agora);
        }
    }

    /// Liga ou desliga a abelha fixa do perfil. Ligar grava e abre o programa
    /// dela; desligar só grava: a abelha recebe o evento e sai sozinha.
    fn fixar_abelha(&mut self, ligar: bool, agora: f64) {
        let Some(perfil) = self.perfil.as_mut() else { return };
        if let Err(e) = api::definir_abelha_fixa(perfil.id, ligar) {
            self.erro(format!("Não consegui salvar a abelha fixa: {e}"), agora);
            return;
        }
        perfil.abelha_fixa = ligar;
        let id = perfil.id;
        if ligar && let Err(e) = sistema::abrir_abelha_fixa(id) {
            // Sem o programa, a opção volta a desligada para não mentir.
            let _ = api::definir_abelha_fixa(id, false);
            if let Some(p) = self.perfil.as_mut() {
                p.abelha_fixa = false;
            }
            self.erro(format!("Não consegui abrir a abelha fixa: {e}"), agora);
        }
    }

    /// A abelha fixa pediu para mostrar uma tarefa (ou só a janela): abre e
    /// traz a janela para a frente.
    fn atender_abertura(&mut self, tarefa: i64, agente: i64, ctx: &egui::Context) {
        if tarefa != 0 {
            self.abrir_tarefa(tarefa, (agente != 0).then_some(agente));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Perfil sem projeto: um convite para adicionar o primeiro.
    fn sem_projetos(&mut self, ui: &mut egui::Ui) {
        let pode = self.pode_mudar();
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            ui.allocate_ui(egui::vec2(460.0, 0.0), |ui| {
                tema::moldura_janela().show(ui, |ui| {
                    ui.set_width(412.0);
                    tema::cabecalho(ui, "Nenhum projeto ainda", "Adicione um repositório git ou uma pasta de trabalho para começar a organizar as tarefas.");
                    ui.add_space(16.0);
                    if tema::botao_principal(ui, "Adicionar projeto", pode).clicked()
                        && let Some(perfil) = &self.perfil
                    {
                        self.dialogo = Some(Dialogo::NovoProjeto(dialogos::NovoProjeto::new(perfil.id)));
                    }
                });
            });
        });
    }

    /// O fone da abelha: o microfone aberto para um comando ou para o
    /// ditado; com a janela à vista a abelha fixa se esconde, então o "ouvir o
    /// nome" dela aparece aqui (o microfone aberto fica sempre à vista).
    fn fone_da_abelha(&self) -> Option<mascote::Fone> {
        if self.falada.ouvindo_comando() || self.ditado.estado().ouvindo() {
            Some(mascote::Fone::Ouvindo)
        } else if self.falada.microfone_aberto() || self.perfil.as_ref().is_some_and(|p| p.abelha_fixa && p.voz.voz_nome) {
            Some(mascote::Fone::Esperando)
        } else {
            None
        }
    }

    /// A barra lateral deste quadro: o trilho e o painel (em `lateral.rs`),
    /// com o que a tela sabe agora.
    fn mostrar_lateral(&mut self, ui: &mut egui::Ui, agora: f64, linha: &str, rodando: bool) -> lateral::Saida {
        self.icones.atualizar(ui.ctx(), &self.modelo.projetos);
        let lugar = match self.tela {
            Tela::Tarefa { id, foco } => lateral::Lugar::Tarefa { id, foco },
            Tela::Lousa(ws) => lateral::Lugar::Lousa(ws),
            Tela::Conhecimento(ws) => lateral::Lugar::Conhecimento(ws),
            Tela::Rotinas(ws) => lateral::Lugar::Rotinas(ws),
            Tela::Arquivos(ws) => lateral::Lugar::Arquivos(ws),
            Tela::Banco => lateral::Lugar::Banco,
            Tela::Conversas => lateral::Lugar::Conversas(self.conversas.escolhida),
            Tela::Registro(registro::Aba::Historico) => lateral::Lugar::Historico,
            Tela::Registro(registro::Aba::Daily) => lateral::Lugar::Daily,
            Tela::Registro(registro::Aba::Sprint) => lateral::Lugar::Sprint,
            Tela::Visao => lateral::Lugar::Visao,
            Tela::Quadro | Tela::Entrada(_) => lateral::Lugar::Quadro,
        };
        let vista = lateral::Vista {
            projetos: &self.modelo.projetos,
            tarefas: &self.modelo.tarefas,
            perfil: self.perfil.as_ref(),
            perfis: &self.perfis,
            tema: self.tema,
            escopo: self.escopo,
            lugar,
            pedidos_banco: self.modelo.aprovacoes.len(),
            conexoes_banco: self.banco.conexoes.len(),
            demo: self.demo,
            pode: self.pode_mudar(),
            rodando,
            linha,
            fone: self.fone_da_abelha(),
            // COLMEIA_SEM_ABELHA=1 desliga a abelha, como a opção por perfil.
            com_abelha: !self.sem_abelha,
            agora,
            uso: &self.modelo.uso,
            icones: &self.icones,
            sugestoes: &self.modelo.sugestoes,
            atualizacao: &self.atualizacao,
        };
        let saida = self.lateral.mostrar(ui, &mut self.abelha, &vista);
        // Na tela de bancos, o miolo do painel é o painel dos bancos.
        if let Some(b) = &saida.banco {
            let mut filho = ui.new_child(egui::UiBuilder::new().id_salt("painel-bancos").max_rect(b.miolo).layout(egui::Layout::top_down(egui::Align::Min)));
            filho.shrink_clip_rect(b.recorte);
            if b.opacidade < 1.0 {
                filho.multiply_opacity(b.opacidade);
            }
            self.banco.painel(&mut filho, &self.modelo.aprovacoes);
        }
        saida
    }

    /// O que foi pedido na barra lateral. Devolve se a abelha foi clicada
    /// (o clique não conta como "fora" do resumo que ele abriu).
    fn tratar_lateral(&mut self, acoes: Vec<lateral::Acao>, ctx: &egui::Context) -> bool {
        use lateral::Acao;
        let mut abelha_clicada = false;
        for acao in acoes {
            match acao {
                Acao::Escopo(escopo) => self.mudar_escopo(escopo),
                Acao::VisaoDeTodos => {
                    self.mudar_escopo(Escopo::Perfil);
                    self.tela = Tela::Visao;
                    self.abelha.resumo_aberto = false;
                }
                Acao::AbrirTarefa { tarefa, agente } => self.abrir_tarefa(tarefa, agente),
                Acao::Lousa(ws) => self.abrir_lousa_do_workspace(ws),
                Acao::Conhecimento(ws) => {
                    self.conhecimento.abrir(ws);
                    self.tela = Tela::Conhecimento(ws);
                    self.abelha.resumo_aberto = false;
                    self.filtro = None;
                }
                Acao::Rotinas(ws) => {
                    self.rotinas.abrir(ws);
                    self.tela = Tela::Rotinas(ws);
                    self.abelha.resumo_aberto = false;
                    self.filtro = None;
                }
                Acao::Arquivos(ws) => {
                    self.tela = Tela::Arquivos(ws);
                    self.abelha.resumo_aberto = false;
                }
                Acao::NovaTarefa(projeto) => self.nova_tarefa_no_projeto(projeto),
                Acao::Conversas(tarefa) => {
                    if let Some(t) = tarefa {
                        self.conversas.escolher(t);
                    }
                    self.tela = Tela::Conversas;
                    self.abelha.resumo_aberto = false;
                }
                Acao::EditarWorkspace(ws) => {
                    if let Some(p) = self.modelo.projetos.iter().find(|p| p.workspace_id == ws) {
                        let d = dialogos::EditarWorkspace::new(ws, &p.workspace, self.icones.do_workspace(ws).cloned());
                        self.dialogo = Some(Dialogo::EditarWorkspace(d));
                    }
                }
                Acao::Bancos => self.alternar_banco(true),
                Acao::NovoProjeto(workspace) => {
                    if let Some(perfil) = &self.perfil {
                        self.dialogo = Some(Dialogo::NovoProjeto(dialogos::NovoProjeto::new(perfil.id).no_workspace(workspace)));
                    }
                }
                Acao::ApagarWorkspace(ws) => self.pedir_apagar_workspace(ws),
                Acao::RemoverProjeto { id, nome } => self.dialogo = Some(Dialogo::RemoverProjeto { id, nome, erro: None }),
                Acao::LerPerfis => self.perfis = api::perfis().unwrap_or_else(|_| self.perfis.clone()),
                Acao::TrocarPerfil(perfil) => self.entrar(perfil, ctx),
                Acao::Entrada { criar } => {
                    self.perfil = None;
                    self.ouvinte = None;
                    self.tela = Tela::Entrada(Box::new(entrada::Entrada::new(criar)));
                }
                Acao::Tema(opcao) => self.mudar_tema(opcao, ctx),
                Acao::TempoAgentes(mostrar) => self.mudar_tempo(ctx, mostrar),
                Acao::AvisoCaptura(mostrar) => {
                    if let Some(perfil) = &mut self.perfil {
                        perfil.aviso_captura = mostrar;
                        let _ = api::definir_aviso_captura(perfil.id, mostrar);
                    }
                }
                Acao::Mascote => {
                    if let Some(perfil) = &self.perfil {
                        self.dialogo = Some(Dialogo::Mascote(dialogos::EscolhaMascote::new(&perfil.mascote_modelo, &perfil.mascote_nome)));
                    }
                }
                Acao::AbelhaFixa(ligar) => self.fixar_abelha(ligar, ctx.input(|i| i.time)),
                Acao::Ditado => {
                    let ligado = self.perfil.as_ref().is_some_and(|p| p.ditado);
                    let preferido = self.perfil.as_ref().map_or("base", |p| p.voz.voz_modelo.as_str());
                    self.dialogo = Some(Dialogo::Ditado(dialogos::AjustesDitado::new(ligado, preferido)));
                }
                Acao::Proximo => self.proximo_que_precisa(),
                Acao::Linha => self.alternar_linha(),
                Acao::Daily => self.abrir_daily(),
                Acao::Pagina(pagina, ws) => self.abrir_pagina(pagina, ws),
                // Com os comandos falados, o clique é para falar; o resumo fica no botão direito.
                Acao::Abelha if self.falada.ouve() => {
                    self.abelha.resumo_aberto = false;
                    self.falada.alternar();
                    abelha_clicada = true;
                }
                Acao::Abelha | Acao::ResumoDaAbelha => {
                    self.abelha.resumo_aberto = !self.abelha.resumo_aberto;
                    abelha_clicada = true;
                }
                Acao::Voz => {
                    if let Some(p) = &self.perfil {
                        self.dialogo = Some(Dialogo::Voz(Box::new(ajustes_voz::AjustesVoz::new(p))));
                    }
                }
                Acao::PerguntaIA => {
                    if let Some(p) = &self.perfil {
                        self.dialogo = Some(Dialogo::Voz(Box::new(ajustes_voz::AjustesVoz::pergunta(p))));
                    }
                }
                // Lido de novo ao abrir: os agentes rodando agora mudam o que atualizar faz.
                Acao::Atualizacao => {
                    if let Ok(e) = api::ver_atualizacao() {
                        self.atualizacao = e;
                    }
                    self.dialogo = Some(Dialogo::Atualizacao(dialogos::Atualizacao::new(self.atualizacao.clone())));
                }
                Acao::Novidades => self.dialogo = Some(Dialogo::Novidades(dialogos::Novidades::da_versao_instalada())),
                Acao::Levar => self.dialogo = Some(Dialogo::Levar(Box::new(levar::Levar::new()))),
                Acao::Trazer => self.dialogo = Some(Dialogo::Trazer(Box::new(levar::Trazer::new()))),
                Acao::ProcurarAtualizacao(ligado) => match api::procurar_ao_abrir(ligado) {
                    Ok(()) => self.atualizacao.procurar = ligado,
                    Err(e) => self.erro(format!("Não consegui mudar a opção: {e}"), ctx.input(|i| i.time)),
                },
            }
        }
        abelha_clicada
    }

    fn mudar_tema(&mut self, opcao: tema::Escolha, ctx: &egui::Context) {
        self.tema = opcao;
        self.tema.aplicar(ctx);
        if !self.demo
            && let Some(perfil) = &mut self.perfil
        {
            perfil.tema = self.tema.chave().into();
            let _ = api::definir_tema(perfil.id, self.tema.chave());
        }
    }

    /// Os pedidos de consulta ao banco dos agentes da tarefa, entre o
    /// cabeçalho e o terminal; depois da decisão, a linha com o desfecho.
    fn pedidos_de_consulta(&mut self, ui: &mut egui::Ui, tarefa: i64, agentes: &[AgenteTela], agora: f64) {
        let pendentes: Vec<api::Aprovacao> = self.modelo.aprovacoes_da_tarefa(tarefa).cloned().collect();
        self.pedidos_consulta.retain(|id, _| self.modelo.aprovacoes.iter().any(|a| a.id == *id));
        let mut respostas = Vec::new();
        for a in &pendentes {
            let estado = self.pedidos_consulta.entry(a.id.clone()).or_insert_with(banco::aprovacao::Estado::novo);
            if let Some(r) = banco::aprovacao::cartao(ui, a, estado, self.banco.chaveiro) {
                respostas.push((a.id.clone(), r));
            }
            ui.add_space(8.0);
        }
        for agente in agentes {
            if pendentes.iter().any(|a| a.agente_id == agente.id) {
                continue;
            }
            if let Some(r) = self.modelo.resolvidas.get(&agente.id).filter(|r| r.tarefa == tarefa) {
                banco::aprovacao::resolvida(ui, r);
                ui.add_space(4.0);
            }
        }
        self.responder_pedidos(ui.ctx(), respostas);
        self.receber_respostas_pedido(agora);
    }

    /// Manda ao núcleo as respostas aos pedidos de consulta (numa thread).
    fn responder_pedidos(&mut self, ctx: &egui::Context, respostas: Vec<(String, banco::aprovacao::Resposta)>) {
        for (id, resposta) in respostas {
            if let Some(estado) = self.pedidos_consulta.get_mut(&id) {
                estado.enviando = true;
                estado.erro = None;
                estado.erro_senha = None;
            }
            let envio = self.respostas_pedido.0.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let resultado = match resposta {
                    banco::aprovacao::Resposta::Aprovar { senha, guardar } => api::responder_aprovacao(&id, true, "", &senha, guardar),
                    banco::aprovacao::Resposta::Recusar { motivo } => api::responder_aprovacao(&id, false, &motivo, "", false),
                };
                let _ = envio.send((id, resultado));
                ctx.request_repaint();
            });
        }
    }

    /// O que o núcleo respondeu às respostas dos pedidos.
    fn receber_respostas_pedido(&mut self, agora: f64) {
        while let Ok((id, resultado)) = self.respostas_pedido.1.try_recv() {
            let Some(estado) = self.pedidos_consulta.get_mut(&id) else { continue };
            // Aceita, a consulta ainda roda no núcleo (até 30 s): o cartão
            // fica em "Conectando…" até o evento de resolvida tirá-lo, sem
            // deixar aprovar de novo um pedido que já saiu da fila.
            estado.enviando = resultado.is_ok();
            match resultado {
                Ok(()) => {}
                // Senha errada: o pedido continua (mesmo prazo); o campo volta
                // vazio, com o foco, e o agente não fica sabendo.
                Err(e) if e.starts_with("Usuário ou senha recusados") => {
                    estado.senha.clear();
                    estado.erro_senha = Some(e);
                    estado.focar_senha = true;
                }
                Err(e) => {
                    estado.erro = Some(e.clone());
                    self.erro(format!("Não consegui responder o pedido: {e}"), agora);
                }
            }
        }
    }

    /// Aviso do rodapé: some sozinho; pede um único redesenho para o momento de sumir.
    fn mostrar_aviso(&mut self, ctx: &egui::Context, agora: f64) {
        let Some(aviso) = &self.aviso else {
            return;
        };
        if agora >= aviso.ate {
            self.aviso = None;
            return;
        }
        let ancora = self.ancora_aviso.unwrap_or_else(|| ctx.content_rect().center_bottom() - egui::vec2(0.0, 24.0));
        // O aviso sem prazo (o agente respondeu) fica até ser visto ou fechado.
        let fixo = aviso.ate.is_infinite();
        let clique = tema::aviso(ctx, ancora, aviso.tipo, &aviso.texto, aviso.acao.map(|(t, _)| t), fixo);
        if !fixo {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(aviso.ate - agora));
        }
        match clique {
            tema::CliqueAviso::Nada => return,
            tema::CliqueAviso::Fechar => {
                self.aviso = None;
                return;
            }
            tema::CliqueAviso::Acao => {}
        }
        let Some((_, acao)) = aviso.acao else { return };
        self.aviso = None;
        match acao {
            AcaoAviso::DesfazerCaptura(anexo) => match api::remover_anexo(anexo) {
                Ok(()) => self.avisar(TipoAviso::Neutro, "Captura desfeita", agora),
                Err(e) => self.erro(format!("Não consegui desfazer a captura: {e}"), agora),
            },
            AcaoAviso::Abrir { tarefa, agente } => self.abrir_tarefa(tarefa, Some(agente)),
            AcaoAviso::Lousa(dono, acao) => {
                let mut nao_desfez = false;
                if let Some(l) = self.lousas.get_mut(&dono) {
                    match acao {
                        AcaoLousa::Desfazer(numero) => nao_desfez = !l.desfazer_comando(ctx, numero),
                        AcaoLousa::Ver => l.ver_novos(),
                        AcaoLousa::Tentar => l.tentar_de_novo(ctx),
                    }
                }
                if nao_desfez {
                    self.avisar(TipoAviso::Alerta, "Não dá mais para desfazer", agora);
                }
            }
            AcaoAviso::VerAbelha => self.abelha.resumo_aberto = true,
            AcaoAviso::VerPedido(tarefa) => {
                let aba = match self.tela {
                    Tela::Registro(registro::Aba::Sprint) => registro::Aba::Sprint,
                    _ => registro::Aba::Daily,
                };
                if let Some(projeto) = self.modelo.tarefas.iter().find(|t| t.id == tarefa).map(|t| t.projeto_id)
                    && !self.escopo.contem(projeto, &self.modelo.projetos)
                {
                    self.mudar_escopo(Escopo::Projeto(projeto));
                }
                self.tela = Tela::Registro(aba);
                self.registro.marcar_suja();
                self.registro.rolar_ate = Some(tarefa);
            }
        }
    }

    /// Atalhos da Colmeia: Ctrl+Shift+letra, tirados da fila antes de o
    /// terminal ler (como nos terminais do GNOME).
    fn atalhos(&mut self, ctx: &egui::Context) {
        if self.dialogo.is_some() || self.demo || self.apresentacao.is_some() || self.palco.is_some() || self.banco.modal_aberto() {
            return;
        }
        let atalho = |tecla| ctx.input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, tecla));
        // O Play, com as teclas do IntelliJ: Shift+F10 roda, Ctrl+F2 para. Na
        // tarefa, roda na pasta dela; no quadro, no projeto em foco.
        if !self.play.dialogo_aberto() && self.pode_mudar() {
            let onde = match self.tela {
                Tela::Tarefa { id, .. } => self.modelo.tarefas.iter().find(|t| t.id == id).map(|t| (t.projeto_id, t.id)),
                Tela::Quadro => self.projeto_em_foco().map(|p| (p.id, 0)),
                _ => None,
            };
            if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10))
                && let Some((projeto, tarefa)) = onde
            {
                let nome = self.modelo.projetos.iter().find(|p| p.id == projeto).map(|p| p.nome.clone()).unwrap_or_default();
                let bytes = self.bytes.clone();
                if let Some((tipo, texto)) = self.play.rodar_escolhida(ctx, &bytes, projeto, &nome, tarefa) {
                    let agora = ctx.input(|i| i.time);
                    self.avisar(tipo, &texto, agora);
                }
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F2))
                && let Some((tipo, texto)) = self.play.parar_atual(onde.map(|o| o.0))
            {
                let agora = ctx.input(|i| i.time);
                self.avisar(tipo, &texto, agora);
            }
        }
        // Ctrl+Shift+K: os bancos de dados; de novo, volta para onde estava.
        if atalho(Key::K) {
            self.alternar_banco(false);
        }
        if matches!(self.tela, Tela::Banco) && ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Escape)) {
            self.tela = Tela::Quadro;
            self.tela_antes_do_banco = None;
        }
        if atalho(Key::L) {
            self.alternar_linha();
        }
        if atalho(Key::D) {
            self.abrir_daily();
        }
        // Na lousa do workspace, F5 apresenta a lousa (Shift+F5: do item selecionado).
        if let Tela::Lousa(ws) = self.tela {
            let dono = api::DonoLousa::workspace(ws);
            let desde = self.lousas.get(&dono).and_then(|l| l.selecao.first().copied());
            if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F5)) {
                self.apresentar_lousa(dono, desde, ctx);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
                self.apresentar_lousa(dono, None, ctx);
            }
        }
        // F5 apresenta a daily ou a sprint (no quadro e na linha do tempo, a
        // daily); Shift+F5 retoma do último slide visto. Fora do terminal em foco.
        if !matches!(self.tela, Tela::Tarefa { .. } | Tela::Lousa(_)) {
            if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F5)) {
                self.apresentar(ctx, Inicio::Retomar, true);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
                let aba = if let Tela::Registro(registro::Aba::Sprint) = self.tela { registro::Aba::Sprint } else { registro::Aba::Daily };
                self.apresentar_leitor(ctx, aba);
            }
        }
        if let Tela::Registro(registro::Aba::Sprint) = self.tela
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S))
        {
            self.registro.salvar_sprint(ctx);
        }
        if atalho(Key::P) {
            self.proximo_que_precisa();
        }
        if atalho(Key::S)
            && let Tela::Tarefa { id, foco } = self.tela
            && foco != 0
        {
            // A captura sairia com outra aba (ou o plano) no lugar do terminal.
            let agora = ctx.input(|i| i.time);
            if !self.na_aba(id, tarefa::Aba::Terminal) {
                self.avisar(TipoAviso::Alerta, "Volte à aba Terminal para capturar", agora);
            } else if self.planos.so_o_plano(foco) {
                self.avisar(TipoAviso::Alerta, "Mostre o terminal para capturar", agora);
            } else {
                self.capturar(foco, id);
            }
        }
        // Na tela Arquivos do workspace, as mesmas buscas da aba.
        if let Tela::Arquivos(ws) = self.tela
            && let Some(a) = self.arquivos_ws.get_mut(&ws)
        {
            if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::P)) {
                a.focar_nome();
            }
            if atalho(Key::F) {
                a.focar_texto();
            }
        }
        // Na tarefa: Ctrl+1…6 trocam a aba; Ctrl+Shift+Q a Lousa e
        // Ctrl+Shift+E os Arquivos (de novo, voltam ao Terminal);
        // Ctrl+Shift+B captura o navegador. Na aba Arquivos, Ctrl+P busca
        // pelo nome e Ctrl+Shift+F pelo texto.
        // Alt+↓/↑: o próximo (ou o anterior) terminal desta tarefa; Alt+→/←: a
        // próxima (ou a anterior) tarefa com agente. Saem da fila antes do
        // terminal, então valem com ou sem foco nele.
        self.atalho_do_terminal_cheio(ctx);
        if let Tela::Tarefa { id, foco } = self.tela {
            let alt = |tecla| ctx.input_mut(|i| i.consume_key(Modifiers::ALT, tecla));
            let agente = if alt(Key::ArrowDown) {
                Some(1)
            } else if alt(Key::ArrowUp) {
                Some(-1)
            } else {
                None
            };
            let tarefa = if alt(Key::ArrowRight) {
                Some(1)
            } else if alt(Key::ArrowLeft) {
                Some(-1)
            } else {
                None
            };
            if let Some(passo) = agente
                && let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == id)
                && let Some(proximo) = vizinho(&t.agentes.iter().map(|a| a.id).collect::<Vec<_>>(), foco, passo)
                && proximo != foco
            {
                self.tela = Tela::Tarefa { id, foco: proximo };
                self.aba = tarefa::Aba::Terminal;
                self.foco_pendente = Some(proximo);
            }
            if let Some(passo) = tarefa
                && let Some(outra) = self.tarefa_vizinha(id, passo)
            {
                self.abrir_tarefa(outra, None);
            }
        }
        if let Tela::Tarefa { id, .. } = self.tela {
            let numeros = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6];
            for (aba, tecla) in tarefa::Aba::TODAS.into_iter().zip(numeros) {
                if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, tecla)) {
                    self.mudar_aba(id, aba, ctx);
                }
            }
            if atalho(Key::Q) {
                self.alternar_aba(id, tarefa::Aba::Lousa, ctx);
            }
            if atalho(Key::E) {
                self.alternar_aba(id, tarefa::Aba::Arquivos, ctx);
            }
            // Ctrl+Shift+R: terminal, plano ou os dois lado a lado.
            if self.na_aba(id, tarefa::Aba::Terminal) && atalho(Key::R) {
                self.proximo_modo_do_plano();
            }
            self.atalho_do_ditado(id, ctx);
            if atalho(Key::B) && self.modelo.navegadores.contains(&id) {
                self.capturar_navegador(id, ctx);
            }
            if self.na_aba(id, tarefa::Aba::Arquivos)
                && let Some(a) = self.abas_arquivos.get_mut(&id)
            {
                if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::P)) {
                    a.focar_nome();
                }
                if atalho(Key::F) {
                    a.focar_texto();
                }
            }
        }
    }

    /// As tarefas com terminal para o Alt+→/←, na ordem da barra lateral
    /// (workspace, projeto e quadro): as em andamento com agente, as
    /// conversas soltas no fim, e sempre a tarefa `atual`.
    fn tarefas_com_terminal(&self, atual: i64) -> Vec<i64> {
        let ordem = |projeto: i64| self.modelo.projetos.iter().position(|p| p.id == projeto).unwrap_or(usize::MAX);
        let mut lista: Vec<&dados::Tarefa> = self
            .modelo
            .tarefas
            .iter()
            .filter(|t| {
                t.id == atual
                    || (!t.agentes.is_empty()
                        && (t.agentes.iter().any(|a| a.ativo) || matches!(t.coluna, dados::Coluna::Trabalhando | dados::Coluna::AguardandoVoce)))
            })
            .collect();
        // sort_by_key é estável: dentro do projeto, fica a ordem do quadro.
        lista.sort_by_key(|t| (t.conversa, ordem(t.projeto_id)));
        lista.into_iter().map(|t| t.id).collect()
    }

    /// Ctrl+Shift+M: segurar para falar. Apertar abre o microfone e soltar
    /// transcreve; as teclas saem da fila antes do terminal. Se a tecla solta
    /// se perder (a janela perdeu o foco), o microfone fecha do mesmo jeito.
    fn atalho_do_ditado(&mut self, tarefa: i64, ctx: &egui::Context) {
        if !self.perfil.as_ref().is_some_and(|p| p.ditado) {
            return;
        }
        let segurado = self.ditado.pelo_atalho && self.ditado.estado().ouvindo();
        let (apertou, soltou, segurando) = ctx.input_mut(|i| {
            let (apertou, soltou) = voz::tirar_atalho(&mut i.events, segurado);
            (apertou, soltou, i.key_down(Key::M))
        });
        if apertou && !self.ditado.estado().ouvindo() {
            self.alternar_ditado(tarefa, true, ctx);
        } else if segurado && (soltou || !segurando) {
            self.ditado.parar();
        }
    }

    /// Ctrl+Shift+L: o histórico; de novo, volta ao quadro.
    fn alternar_linha(&mut self) {
        // Da lousa do workspace, a linha do tempo de todos os projetos (não
        // a do projeto que estava escolhido antes de abrir a lousa).
        if matches!(self.tela, Tela::Lousa(_)) {
            self.escopo = Escopo::Perfil;
            self.registro.marcar_suja();
        }
        self.tela = if matches!(self.tela, Tela::Registro(registro::Aba::Historico)) { Tela::Quadro } else { Tela::Registro(registro::Aba::Historico) };
    }

    /// Ctrl+Shift+D: a daily.
    fn abrir_daily(&mut self) {
        self.tela = Tela::Registro(registro::Aba::Daily);
        self.registro.abrir_daily();
    }

    // Apresentação

    /// F5 e "Apresentar": a daily (ou a sprint, na página da sprint). O deck
    /// já carregado na página vai junto; senão, a apresentação busca.
    fn apresentar(&mut self, ctx: &egui::Context, inicio: Inicio, tela_cheia: bool) {
        let sprint = matches!(self.tela, Tela::Registro(registro::Aba::Sprint));
        let aba = if sprint { registro::Aba::Sprint } else { registro::Aba::Daily };
        if self.registro.sem_o_que_apresentar(aba) {
            return;
        }
        let (deck, periodo) = if sprint {
            match self.registro.periodo_sprint() {
                Some(periodo) => (self.registro.deck(registro::Aba::Sprint).cloned(), Some(periodo)),
                None => return,
            }
        } else {
            (self.registro.deck(registro::Aba::Daily).cloned(), None)
        };
        let inicio = match (inicio, self.ultimo_slide) {
            (Inicio::Retomar, Some((daily, tarefa))) if daily != sprint => Inicio::Tarefa(tarefa),
            (Inicio::Retomar, _) => Inicio::Capa,
            (outro, _) => outro,
        };
        self.abrir_apresentacao(ctx, deck, periodo, inicio, tela_cheia);
    }

    fn abrir_apresentacao(&mut self, ctx: &egui::Context, deck: Option<api::Deck>, periodo: Option<api::PeriodoSprint>, inicio: Inicio, tela_cheia: bool) {
        let Some(perfil) = self.perfil.as_ref().map(|p| p.id) else { return };
        if self.demo || self.apresentacao.is_some() {
            return;
        }
        self.tela_cheia_antes = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if tela_cheia && !self.tela_cheia_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        self.abelha.resumo_aberto = false;
        let mostrar_tempo = self.perfil.as_ref().is_some_and(|p| p.tempo_agentes);
        let a = Apresentacao::nova(ctx, perfil, self.escopo.recorte(), periodo, deck, inicio, tela_cheia || self.tela_cheia_antes, self.tema, mostrar_tempo);
        self.apresentacao = Some(Box::new(a));
    }

    /// Abre o leitor da reunião em tela cheia (o "Apresentar" e o F5).
    fn apresentar_leitor(&mut self, ctx: &egui::Context, aba: registro::Aba) {
        if self.demo || self.apresentacao.is_some() || self.leitor_cheio.is_some() || self.registro.deck(aba).is_none() {
            return;
        }
        if !matches!(self.tela, Tela::Registro(_)) {
            self.tela = Tela::Registro(aba);
        }
        self.tela_cheia_antes = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if !self.tela_cheia_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        self.abelha.resumo_aberto = false;
        self.leitor_cheio = Some(aba);
    }

    /// Sai do leitor em tela cheia: a tela cheia volta como estava e a
    /// página mostra a mesma tarefa.
    fn sair_do_leitor(&mut self, ctx: &egui::Context) {
        if self.leitor_cheio.take().is_none() {
            return;
        }
        if !self.tela_cheia_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.registro.marcar_suja();
        ctx.request_repaint();
    }

    /// Sai da apresentação: a nota pendente já foi salva; a tela cheia, o
    /// tema e a página voltam como estavam, e os avisos guardados aparecem.
    fn sair_da_apresentacao(&mut self, ctx: &egui::Context, agora: f64) {
        let Some(mut a) = self.apresentacao.take() else { return };
        a.encerrar(ctx);
        if a.tela_cheia != self.tela_cheia_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.tela_cheia_antes));
        }
        self.tema.aplicar(ctx);
        if let Some(tarefa) = a.tarefa_atual() {
            self.ultimo_slide = Some((a.daily(), tarefa));
            self.registro.rolar_ate = Some(tarefa);
        }
        if let Some(aviso) = &mut self.aviso
            && aviso.ate.is_finite()
        {
            aviso.ate = agora + 8.0;
        }
        self.registro.marcar_suja();
        ctx.request_repaint();
    }

    // Lousa

    /// Uma mudança de lousa chegou: a lousa aberta aplica; a da tarefa fora
    /// da tela ganha o ponto no chip; o slide da apresentação busca de novo.
    fn lousa_mudou(&mut self, lousa: i64, dono: api::DonoLousa, elementos: Vec<api::ElementoLousa>, removidos: &[i64], agente: i64, agora: f64) {
        let novos = match self.lousas.get_mut(&dono) {
            Some(l) => l.aplicar_evento(lousa, elementos, removidos, agente),
            None if agente != 0 => elementos.len(),
            None => 0,
        };
        if dono.tarefa_id != 0
            && let Some(a) = &mut self.apresentacao
        {
            a.lousa_mudou(dono.tarefa_id);
        }
        if novos == 0 {
            if agente != 0 && !removidos.is_empty() {
                let quem = self.modelo.tarefas.iter().flat_map(|t| &t.agentes).find(|a| a.id == agente).map_or("O agente".to_string(), |a| a.nome());
                let itens = if removidos.len() == 1 { "1 item".to_string() } else { format!("{} itens", removidos.len()) };
                self.avisar(TipoAviso::Neutro, format!("{quem} apagou {itens} da lousa"), agora);
            }
            return;
        }
        let visivel = match self.tela {
            Tela::Lousa(ws) => dono.workspace_id == ws,
            Tela::Tarefa { id, .. } => dono.tarefa_id == id && self.na_aba(id, tarefa::Aba::Lousa),
            Tela::Registro(_) => dono.da_reuniao() && self.registro.lousa_da_reuniao == Some(dono),
            _ => false,
        };
        if !visivel {
            if dono.tarefa_id != 0 {
                self.novidade_na_lousa.insert(dono.tarefa_id);
            }
            return;
        }
        if self.lousas.get(&dono).is_some_and(|l| l.novos_fora_da_vista()) {
            let quem = self.modelo.tarefas.iter().flat_map(|t| &t.agentes).find(|a| a.id == agente).map_or("O agente".to_string(), |a| a.nome());
            let itens = if novos == 1 { "1 item".to_string() } else { format!("{novos} itens") };
            self.avisar_com(TipoAviso::Neutro, format!("{quem} acrescentou {itens}"), "Ver", AcaoAviso::Lousa(dono, AcaoLousa::Ver), agora);
        }
    }

    fn abrir_lousa_do_workspace(&mut self, workspace: i64) {
        self.tela = Tela::Lousa(workspace);
        // Aberta, a lousa já tem o teclado (colar um print logo de cara);
        // uma vez só, sem pedir foco a cada quadro.
        let dono = api::DonoLousa::workspace(workspace);
        self.lousa_ativa_ao_abrir = Some(dono);
        self.voltar_para = None;
        self.abelha.resumo_aberto = false;
        self.filtro = None;
    }

    /// Desenha a lousa do dono na área e devolve o que ela pediu.
    fn mostrar_lousa(&mut self, ui: &mut egui::Ui, area: egui::Rect, dono: api::DonoLousa, agora: f64) -> Vec<lousa::Acao> {
        let ctx = ui.ctx().clone();
        let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
        let pode_mudar = self.pode_mudar();
        let (preferidos, tem_agente) = if dono.workspace_id != 0 {
            (self.modelo.projetos.iter().filter(|p| p.workspace_id == dono.workspace_id).map(|p| p.id).collect(), false)
        } else {
            let t = self.modelo.tarefas.iter().find(|t| t.id == dono.tarefa_id);
            (t.map(|t| vec![t.projeto_id]).unwrap_or_default(), t.is_some_and(|t| t.agentes.iter().any(|a| a.ferramenta != "shell")))
        };
        let l = self.lousas.entry(dono).or_insert_with(|| lousa::Lousa::nova(&ctx, dono, agora));
        if self.lousa_ativa_ao_abrir == Some(dono) {
            self.lousa_ativa_ao_abrir = None;
            l.ativa = true;
        }
        let faixa_global = !self.demo && matches!(self.conexao, Conexao::Fora | Conexao::Antigo);
        let c = lousa::Contexto { perfil, pode_mudar, faixa_global, modelo: &self.modelo, preferidos, tem_agente, agora };
        l.mostrar(ui, area, &c)
    }

    /// O que a lousa pediu: abrir tarefa, avisos, apresentar, pedir ao agente.
    fn tratar_lousa(&mut self, dono: api::DonoLousa, acoes: Vec<lousa::Acao>, ctx: &egui::Context, agora: f64) {
        for acao in acoes {
            match acao {
                lousa::Acao::AbrirTarefa(tarefa) => {
                    self.abrir_tarefa(tarefa, None);
                    // Aberta pelo cartão da lousa do workspace: o "‹ Lousa" volta para lá.
                    if dono.workspace_id != 0 {
                        self.voltar_para = Some(Volta { tela: Destino::Lousa(dono.workspace_id), escopo: self.escopo });
                    }
                }
                lousa::Acao::Avisar(tipo, texto) => self.avisar(tipo, texto, agora),
                lousa::Acao::AvisarDesfazer(texto, numero) => {
                    self.avisar_com(TipoAviso::Neutro, texto, "Desfazer", AcaoAviso::Lousa(dono, AcaoLousa::Desfazer(numero)), agora)
                }
                lousa::Acao::AvisarTentar(texto) => self.avisar_com(TipoAviso::Erro, texto, "Tentar de novo", AcaoAviso::Lousa(dono, AcaoLousa::Tentar), agora),
                lousa::Acao::Apresentar(desde) => self.apresentar_lousa(dono, desde, ctx),
                lousa::Acao::PedirAoAgente(texto) => self.compositor.citar(&texto),
            }
        }
    }

    /// As lousas recebem as respostas e gravam o pendente, mesmo fora da tela.
    fn andar_lousas(&mut self, ctx: &egui::Context, agora: f64) {
        let pode = self.pode_mudar();
        let donos: Vec<api::DonoLousa> = self.lousas.keys().copied().collect();
        for dono in donos {
            let acoes = self.lousas.get_mut(&dono).map(|l| l.fundo(ctx, agora, pode)).unwrap_or_default();
            self.tratar_lousa(dono, acoes, ctx, agora);
        }
    }

    /// Apresenta a lousa no palco, em tela cheia (do item dado, ou do começo).
    fn apresentar_lousa(&mut self, dono: api::DonoLousa, desde: Option<i64>, ctx: &egui::Context) {
        let Some(l) = self.lousas.get(&dono) else { return };
        if l.cartoes() == 0 || self.palco.is_some() {
            return;
        }
        let palco = lousa::palco::Palco::novo(l.modelo.elementos.clone(), desde, self.tema);
        self.tela_cheia_antes = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if !self.tela_cheia_antes {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        self.abelha.resumo_aberto = false;
        self.palco = Some((dono, Box::new(palco)));
    }

    fn sair_do_palco(&mut self, ctx: &egui::Context) {
        if let Some((_, mut palco)) = self.palco.take() {
            palco.encerrar(ctx);
            if !self.tela_cheia_antes {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            self.tema.aplicar(ctx);
            ctx.request_repaint();
        }
    }

    // Navegador da tarefa

    /// Há Chrome ou Chromium? Lido do núcleo uma vez.
    fn tem_navegador(&mut self) -> bool {
        if self.navegador.is_none() {
            self.navegador = api::info_navegador().ok();
        }
        self.navegador.as_ref().is_some_and(|n| n.instalado)
    }

    /// Clique no "Navegador": sem Chrome, explica; aberto, traz para frente;
    /// fechado, abre o último endereço da tarefa (ou pede um).
    fn clique_navegador(&mut self, tarefa: i64, botao: egui::Rect, ctx: &egui::Context, _agora: f64) {
        if !self.tem_navegador() {
            self.popover_navegador = Some(PopoverNavegador::SemChrome { botao, quadros: 0 });
            return;
        }
        if self.modelo.navegadores.contains(&tarefa) {
            self.abrir_navegador(tarefa, String::new(), ctx);
        } else if let Some(url) = self.enderecos.get(&tarefa).cloned() {
            self.abrir_navegador(tarefa, url, ctx);
        } else {
            self.pedir_endereco(tarefa, botao);
        }
    }

    fn pedir_endereco(&mut self, tarefa: i64, botao: egui::Rect) {
        if !self.tem_navegador() {
            self.popover_navegador = Some(PopoverNavegador::SemChrome { botao, quadros: 0 });
            return;
        }
        let url = self.enderecos.get(&tarefa).cloned().unwrap_or_default();
        self.popover_navegador = Some(PopoverNavegador::Endereco { tarefa, botao, url, erro: None, focar: true, quadros: 0 });
    }

    /// Conta ao núcleo, quando muda, se a tela mostra algo que pode estar
    /// compartilhado: a apresentação, a Daily e a Sprint. Enquanto isso, o
    /// navegador que o agente abrir fica fora da tela (a captura funciona) e
    /// não cobre os cartões nem o aviso "respondeu · Ver"; o botão
    /// "Navegador" da tarefa o traz para o lado. Vai junto a geometria ao
    /// lado da janela, para o agente não abrir num lugar inventado.
    fn avisar_tela(&mut self, ctx: &egui::Context) {
        let Some(perfil) = self.perfil.as_ref().map(|p| p.id) else { return };
        if self.demo || self.conexao != Conexao::Ligado {
            return;
        }
        let compartilhavel = self.apresentacao.is_some()
            || self.palco.is_some()
            || matches!(self.tela, Tela::Registro(registro::Aba::Daily) | Tela::Registro(registro::Aba::Sprint));
        let geometria = ctx.input(|i| gaveta::geometria_ao_lado(i.viewport().outer_rect, i.viewport().monitor_size, i.pixels_per_point, None));
        if self.tela_avisada == Some((perfil, compartilhavel, geometria)) {
            return;
        }
        self.tela_avisada = Some((perfil, compartilhavel, geometria));
        avisar_apresentando(perfil, compartilhavel, geometria);
    }

    /// Abre (ou traz para frente) a janela da tarefa ao lado da Colmeia.
    fn abrir_navegador(&mut self, tarefa: i64, url: String, ctx: &egui::Context) {
        let topo = self.topo_terminal;
        let geometria = ctx.input(|i| {
            let topo = topo.and_then(|t| Some(i.viewport().inner_rect?.top() + t));
            gaveta::geometria_ao_lado(i.viewport().outer_rect, i.viewport().monitor_size, i.pixels_per_point, topo)
        });
        let envio = self.respostas_navegador.0.clone();
        let ctx = ctx.clone();
        self.abrindo_navegador = Some(tarefa);
        std::thread::spawn(move || {
            let resultado = api::abrir_navegador(tarefa, &url, geometria);
            let _ = envio.send(RespostaNavegador::Aberto { tarefa, url, resultado });
            ctx.request_repaint();
        });
    }

    fn capturar_navegador(&mut self, tarefa: i64, ctx: &egui::Context) {
        let envio = self.respostas_navegador.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = envio.send(RespostaNavegador::Capturado { tarefa, resultado: api::capturar_navegador(tarefa) });
            ctx.request_repaint();
        });
    }

    fn receber_navegador(&mut self, agora: f64) {
        while let Ok(r) = self.respostas_navegador.1.try_recv() {
            match r {
                RespostaNavegador::Aberto { tarefa, url, resultado } => {
                    self.abrindo_navegador = None;
                    match resultado {
                        Ok(()) => {
                            if !url.is_empty() {
                                self.enderecos.insert(tarefa, url);
                            }
                            self.modelo.navegadores.insert(tarefa);
                            if matches!(self.popover_navegador, Some(PopoverNavegador::Endereco { tarefa: t, .. }) if t == tarefa) {
                                self.popover_navegador = None;
                            }
                        }
                        // A URL recusada aparece embaixo do campo; o resto, no aviso.
                        Err(e) => match &mut self.popover_navegador {
                            Some(PopoverNavegador::Endereco { tarefa: t, erro, .. }) if *t == tarefa => *erro = Some(e),
                            _ => self.erro(format!("O navegador não abriu: {e}"), agora),
                        },
                    }
                }
                RespostaNavegador::Capturado { tarefa, resultado } => match resultado {
                    Ok(anexo) => {
                        let titulo = self.modelo.tarefas.iter().find(|t| t.id == tarefa).map(|t| t.titulo.clone()).unwrap_or_default();
                        self.avisar_com(
                            TipoAviso::Neutro,
                            format!("Captura do navegador anexada a «{titulo}»"),
                            "Desfazer",
                            AcaoAviso::DesfazerCaptura(anexo),
                            agora,
                        );
                    }
                    Err(e) => self.erro(e, agora),
                },
                RespostaNavegador::Fechado(Err(e)) => self.erro(e, agora),
                RespostaNavegador::Fechado(Ok(())) => {}
            }
        }
    }

    /// A caixa de endereço ou o aviso de "sem Chrome", presos ao botão.
    fn mostrar_popover_navegador(&mut self, ctx: &egui::Context) {
        let p = cores();
        let Some(pop) = &mut self.popover_navegador else { return };
        let mut fechar = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut abrir = None;
        let abrindo = self.abrindo_navegador.is_some();
        let (botao, quadros) = match pop {
            PopoverNavegador::Endereco { botao, quadros, .. } | PopoverNavegador::SemChrome { botao, quadros } => (*botao, quadros),
        };
        *quadros = quadros.saturating_add(1);
        let primeiro = *quadros <= 1;
        let area = egui::Area::new(egui::Id::new("popover-navegador"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(botao.right_bottom() + egui::vec2(0.0, 6.0))
            .show(ctx, |ui| {
                tema::moldura_flutuante().show(ui, |ui| match pop {
                    PopoverNavegador::SemChrome { .. } => {
                        ui.set_width(360.0 - 32.0);
                        ui.horizontal(|ui| {
                            let titulo = ui.painter().layout_no_wrap("Nenhum Chrome ou Chromium instalado".into(), tema::forte(14.0), p.texto);
                            // O ponto no meio da linha do título (a altura da linha, não a do bloco).
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, titulo.size().y), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 4.0, p.alerta);
                            ui.label(texto_forte("Nenhum Chrome ou Chromium instalado", 14.0).color(p.texto));
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new("Instale o Chromium ou aponte a variável").color(p.texto).size(13.0));
                            tema::tecla(ui, "COLMEIA_NAVEGADOR");
                            ui.label(RichText::new("para o executável.").color(p.texto).size(13.0));
                        });
                    }
                    PopoverNavegador::Endereco { tarefa, url, erro, focar, .. } => {
                        ui.set_width(380.0 - 32.0);
                        let resposta = tema::campo(ui, "Endereço", url, "localhost:5173 ou https://…");
                        if std::mem::take(focar) {
                            resposta.request_focus();
                        }
                        // O erro era do endereço anterior: some ao editar.
                        if resposta.changed() {
                            *erro = None;
                        }
                        let enter = resposta.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if let Some(e) = erro {
                            ui.add_space(4.0);
                            ui.label(RichText::new(e.as_str()).color(p.erro).size(12.5));
                        }
                        ui.add_space(10.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let rotulo = if abrindo { "Abrindo…" } else { "Abrir ao lado" };
                            let pode = !url.trim().is_empty() && !abrindo;
                            if (tema::botao_principal(ui, rotulo, pode).clicked() || enter) && pode {
                                *erro = None;
                                abrir = Some((*tarefa, gaveta::normalizar_endereco(url)));
                            }
                        });
                    }
                });
            });
        let fora = ctx.input(|i| i.pointer.any_released() && i.pointer.interact_pos().is_some_and(|pos| !area.response.rect.contains(pos)));
        fechar |= fora && !primeiro;
        if let Some((tarefa, url)) = abrir {
            self.abrir_navegador(tarefa, url, ctx);
        } else if fechar {
            self.popover_navegador = None;
        }
    }

    /// Ao conectar, uma vez: o núcleo olha a versão mais nova (a resposta vem
    /// pelo evento) e diz como foi a última troca, se houve.
    fn procurar_atualizacao(&mut self, agora: f64) {
        match api::procurar_atualizacao() {
            Ok(mut e) => {
                let aviso = std::mem::take(&mut e.aviso);
                self.atualizacao = e;
                if !aviso.is_empty() {
                    let tipo = if aviso.contains("voltou") { TipoAviso::Alerta } else { TipoAviso::Neutro };
                    self.avisar(tipo, &aviso, agora);
                }
            }
            // Um núcleo de antes da atualização não tem a rota: nada a mostrar.
            Err(e) => eprintln!("procurando a versão nova: {e}"),
        }
    }

    /// A versão nova mudou de estado. Reiniciando, a janela fecha: a troca
    /// abre a tela da versão nova sozinha.
    fn atualizacao_mudou(&mut self, e: api::EstadoAtualizacao, ctx: &egui::Context) {
        if let Some(Dialogo::Atualizacao(d)) = &mut self.dialogo {
            d.estado = e.clone();
        }
        if e.estado == "reiniciando" {
            self.pode_fechar = true;
            for l in self.lousas.values_mut() {
                l.gravar_ja();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.atualizacao = e;
    }

    /// Fechar a janela não para os agentes: com algum rodando, a Colmeia pergunta.
    fn ao_fechar(&mut self, ctx: &egui::Context) {
        // Fechar a janela grava a lousa na hora (esperando a resposta).
        if ctx.input(|i| i.viewport().close_requested()) {
            for l in self.lousas.values_mut() {
                l.gravar_ja();
            }
        }
        if self.pode_fechar || self.demo || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let rodando = self.modelo.tarefas.iter().flat_map(|t| &t.agentes).filter(|a| a.ativo).count();
        if rodando == 0 {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if !matches!(self.dialogo, Some(Dialogo::Fechar { .. })) {
            self.dialogo = Some(Dialogo::Fechar { rodando, erro: None });
        }
    }
}

/// O que a caixa de um agente pede ao painel da tarefa.
enum Pedido {
    Focar(i64),
    Iniciar(i64),
    Remover(i64),
    Capturar(i64),
    /// Apagar as mensagens guardadas do agente (quantas são).
    LimparHistorico(i64, usize),
}

/// Cartão de um agente parado, no meio da caixa: como terminou e o que fazer.
/// Na miniatura só o texto; o clique foca a caixa.
fn cartao_de_fim(ui: &mut egui::Ui, centro: egui::Pos2, agente: &AgenteTela, focado: bool, pode: bool) -> Option<Pedido> {
    let p = cores();
    let mut pedido = None;
    let visual = agente.visual();
    let largura = if focado { 340.0 } else { 220.0 };
    let area = egui::Rect::from_center_size(centro, egui::vec2(largura, if focado { 110.0 } else { 50.0 }));
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Center)));
    egui::Frame::new()
        .fill(p.superficie_alta)
        .stroke(Stroke::new(1.0, p.borda))
        .corner_radius(CornerRadius::same(tema::RAIO_SUPERFICIE))
        .inner_margin(egui::Margin::same(if focado { 16 } else { 10 }))
        .shadow(tema::sombra(6, 18))
        .show(&mut filho, |ui| {
            ui.set_width(largura - if focado { 32.0 } else { 20.0 });
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(agente.texto_estado()).color(visual.cor()).size(if focado { 13.5 } else { 12.0 }));
                if !focado {
                    return;
                }
                ui.add_space(12.0);
                let rotulo = if agente.ferramenta == "claude" { "Retomar conversa" } else { "Iniciar de novo" };
                ui.horizontal(|ui| {
                    let largura_botoes = ui.painter().layout_no_wrap(rotulo.into(), tema::forte(13.5), p.texto).size().x + 32.0 + 8.0 + 90.0;
                    ui.add_space(((ui.available_width() - largura_botoes) / 2.0).max(0.0));
                    if tema::botao_principal(ui, rotulo, pode).clicked() {
                        pedido = Some(Pedido::Iniciar(agente.id));
                    }
                    ui.add_space(8.0);
                    if tema::botao_secundario_com(ui, "Remover", pode).clicked() {
                        pedido = Some(Pedido::Remover(agente.id));
                    }
                });
            });
        });
    pedido
}

/// Um passo do caminho no topo: suave, com a cor do texto e a mãozinha ao
/// passar o mouse, seguido do "›". Devolve se foi clicado.
fn migalha(ui: &mut egui::Ui, texto: &str) -> bool {
    let p = cores();
    let id = ui.id().with(("migalha", texto));
    let em_cima = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let r = ui
        .add(egui::Label::new(RichText::new(texto).color(if em_cima { p.texto } else { p.suave })).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() != em_cima {
        ui.ctx().data_mut(|d| d.insert_temp(id, r.hovered()));
        ui.ctx().request_repaint();
    }
    ui.label(RichText::new("›").color(p.suave));
    r.clicked()
}

/// A cor do texto (para medir antes de desenhar).
fn p_texto() -> Color32 {
    cores().texto
}

/// O nome de cada projeto do recorte nos cartões do quadro: com o workspace
/// na frente ("trabalho-x · loja-web") quando o nome se repete no recorte,
/// como na linha do tempo.
fn rotulos_de_projeto(projetos: &[Projeto], no_escopo: &HashSet<i64>) -> HashMap<i64, String> {
    let no_recorte: Vec<&Projeto> = projetos.iter().filter(|p| no_escopo.contains(&p.id)).collect();
    no_recorte
        .iter()
        .map(|p| {
            let repetido = no_recorte.iter().filter(|o| o.nome == p.nome).count() > 1;
            (p.id, if repetido && !p.workspace.is_empty() { format!("{} · {}", p.workspace, p.nome) } else { p.nome.clone() })
        })
        .collect()
}

/// "Mostrar tempo dos agentes" no "⋯", com a marca quando ligada. Sem o
/// núcleo, inativa e dizendo o último valor conhecido.
fn opcao_tempo(ui: &mut egui::Ui, tempo: bool, pode: bool) -> bool {
    if pode {
        tema::opcao_menu(ui, "Mostrar tempo dos agentes", tempo)
    } else {
        tema::opcao_menu_com(ui, "Mostrar tempo dos agentes", Some(if tempo { "ligado" } else { "desligado" }), false)
    }
}

/// O chip "Ver" nunca fica mais estreito que isto ("Ver: todos os p…").
const CHIP_VER_MINIMO: f32 = 140.0;

/// Como o grupo da direita da barra do registro cabe: a caixa do tempo na
/// barra (com o rótulo que coube) ou no "⋯", e "Copiar texto" na barra ou no
/// "⋯". `largura` é o que ele ocupa, para o chip "Ver" ficar com o resto.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ArranjoBarra {
    caixa: Option<&'static str>,
    copiar: bool,
    mais: bool,
    largura: f32,
}

impl Default for ArranjoBarra {
    fn default() -> Self {
        ArranjoBarra { caixa: Some("Mostrar tempo dos agentes"), copiar: true, mais: false, largura: 0.0 }
    }
}

/// Larguras das peças do grupo da direita (medidas com as fontes de verdade).
#[derive(Clone, Copy, Debug)]
struct PecasBarra {
    apresentar: f32,
    copiar: f32,
    mais: f32,
    caixa: f32,
    caixa_curta: f32,
}

/// Escolhe o arranjo que cabe em `livre` deixando ao menos o mínimo do chip
/// "Ver" (o natural, se der). Na linha do tempo só há a caixa (com o rótulo
/// curto, ou no "⋯"); na daily e na sprint a caixa sai primeiro para o "⋯",
/// depois "Copiar texto". A sprint sempre tem o "⋯" (Markdown e Salvar).
fn arranjar_barra(linha: bool, sprint: bool, tem_apresentar: bool, tem_copiar: bool, pecas: PecasBarra, livre: f32, chip: f32) -> ArranjoBarra {
    let cabe = |largura: f32, chip: f32| livre - largura >= chip;
    if linha {
        for (rotulo, largura) in [("Mostrar tempo dos agentes", pecas.caixa), ("Tempo dos agentes", pecas.caixa_curta)] {
            if cabe(largura, CHIP_VER_MINIMO.min(chip)) {
                return ArranjoBarra { caixa: Some(rotulo), copiar: false, mais: false, largura };
            }
        }
        return ArranjoBarra { caixa: None, copiar: false, mais: true, largura: pecas.mais };
    }
    let base = if tem_apresentar { pecas.apresentar } else { 0.0 };
    let copiar = if tem_copiar { pecas.copiar } else { 0.0 };
    let mais_sprint = if sprint { pecas.mais } else { 0.0 };
    let opcoes = [
        (Some("Mostrar tempo dos agentes"), true, sprint, base + copiar + pecas.caixa + mais_sprint),
        (None, true, true, base + copiar + pecas.mais),
        (None, false, true, base + pecas.mais),
    ];
    // Antes de tirar uma peça da barra, o chip encolhe até o mínimo.
    for (caixa, com_copiar, mais, largura) in opcoes {
        if cabe(largura, CHIP_VER_MINIMO.min(chip)) {
            return ArranjoBarra { caixa, copiar: com_copiar, mais, largura };
        }
    }
    let (caixa, copiar, mais, largura) = opcoes[2];
    ArranjoBarra { caixa, copiar, mais, largura }
}

/// O traço que separa partes de um menu: 1 px de borda, 8 px de margem e 4 px em volta.
fn linha_do_menu(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    // A largura do menu (não a disponível, que alargaria o menu inteiro).
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.min_rect().width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment([r.left_center() + egui::vec2(8.0, 0.0), r.right_center() - egui::vec2(8.0, 0.0)], Stroke::new(1.0, cores().borda));
    ui.add_space(4.0);
}

/// Recorta o terminal da imagem da janela e codifica em PNG.
fn recortar_png(imagem: &egui::ColorImage, area: egui::Rect, ppp: f32) -> Result<Vec<u8>, String> {
    let [largura, altura] = imagem.size;
    let x0 = ((area.min.x * ppp).round().max(0.0) as usize).min(largura);
    let y0 = ((area.min.y * ppp).round().max(0.0) as usize).min(altura);
    let x1 = ((area.max.x * ppp).round().max(0.0) as usize).min(largura);
    let y1 = ((area.max.y * ppp).round().max(0.0) as usize).min(altura);
    if x1 <= x0 || y1 <= y0 {
        return Err("o terminal não está visível".into());
    }
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for px in &imagem.pixels[y * largura + x0..y * largura + x1] {
            rgba.extend_from_slice(&px.to_srgba_unmultiplied());
        }
    }
    let mut png = Vec::new();
    let mut codificador = png::Encoder::new(&mut png, (x1 - x0) as u32, (y1 - y0) as u32);
    codificador.set_color(png::ColorType::Rgba);
    codificador.set_depth(png::BitDepth::Eight);
    let mut escritor = codificador.write_header().map_err(|e| e.to_string())?;
    escritor.write_image_data(&rgba).map_err(|e| e.to_string())?;
    escritor.finish().map_err(|e| e.to_string())?;
    Ok(png)
}

fn formatar_vazao(b: u64) -> String {
    match b {
        b if b >= 1024 * 1024 => format!("{:.1} MB/s", b as f64 / 1048576.0),
        b if b >= 1024 => format!("{} KB/s", b / 1024),
        b => format!("{b} B/s"),
    }
}

impl eframe::App for Colmeia {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let agora = ui.input(|i| i.time);
        self.medir(agora);
        self.perfil_atual.store(self.perfil.as_ref().map_or(0, |p| p.id), std::sync::atomic::Ordering::Relaxed);
        if self.vigia_janela.is_none() {
            self.vigia_janela = Some(visivel::vigiar(frame, self.perfil_atual.clone()).is_ok());
        }
        // Fora do X11, minimizar, perder o foco ou voltar chega como evento da janela (há um quadro nessa hora).
        let minimizada = ui.input(|i| i.viewport().minimized.unwrap_or(false) || !i.viewport().focused.unwrap_or(true));
        if self.vigia_janela == Some(false) && minimizada != self.minimizada {
            self.minimizada = minimizada;
            if let Some(p) = &self.perfil {
                eventos::avisar_minimizada(p.id, minimizada);
            }
        }
        let p = cores();
        let ctx = ui.ctx().clone();
        // Mede o atlas das letras antes de qualquer texto do quadro (o cache da lousa depende dele).
        lousa::desenho::geracao_das_fontes(&ctx);

        // A janela: o gradiente e, bem suave por cima, o favo.
        let janela = ui.max_rect();
        self.gradiente.desenhar(ui.painter(), janela);
        self.favo.desenhar(ui.painter(), janela);

        // Sem perfil: só a tela de entrada, sobre o favo.
        if let Tela::Entrada(entrada) = &mut self.tela {
            let mut escolhido = None;
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| escolhido = entrada.mostrar(ui));
            });
            if let Some(perfil) = escolhido {
                self.entrar(perfil, &ctx);
            }
            return;
        }
        self.receber_eventos(&ctx, agora);
        self.aplicar_montagens_mudadas(&ctx, agora);
        self.receber_tempo(agora);
        self.receber_ditado(agora);
        self.receber_falada(&ctx, agora);
        self.receber_capturas(agora);
        self.receber_navegador(agora);
        self.atalhos(&ctx);
        self.conferir_terminal_cheio(&ctx);
        self.ao_fechar(&ctx);
        self.ajustar_ritmos();
        self.ancora_aviso = None;
        self.avisar_tela(&ctx);

        // O leitor em tela cheia: a pauta e a tarefa, sem barra lateral nem topo.
        if let Some(aba) = self.leitor_cheio {
            let mut pedido = None;
            let mut acoes = Vec::new();
            egui::CentralPanel::default().frame(egui::Frame::new().fill(p.fundo)).show(ui, |ui| {
                self.favo.desenhar(ui.painter(), ui.max_rect());
                let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
                self.registro.montando = self.montando.clone();
                self.registro.conectado = self.pode_mudar();
                (acoes, pedido) = self.registro.mostrar_cheio(ui, aba, perfil, self.escopo.recorte());
            });
            for acao in acoes {
                match acao {
                    registro::Acao::AbrirTarefa { tarefa, agente, .. } => {
                        self.sair_do_leitor(&ctx);
                        self.abrir_tarefa(tarefa, agente);
                    }
                    registro::Acao::Avisar(tipo, texto) => self.avisar(tipo, texto, agora),
                    registro::Acao::IrParaQuadro | registro::Acao::Reabrir(_) | registro::Acao::Recorte(_) => {}
                }
            }
            match pedido {
                Some(registro::PedidoCheio::Sair) => self.sair_do_leitor(&ctx),
                Some(registro::PedidoCheio::Tema(opcao)) => {
                    if opcao != self.tema {
                        self.mudar_tema(opcao, &ctx);
                    }
                }
                Some(registro::PedidoCheio::Lousa) => {
                    self.sair_do_leitor(&ctx);
                    let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
                    if self.registro.lousa_da_reuniao.is_none() {
                        self.registro.alternar_lousa_da_reuniao(aba, perfil, &sistema::hoje());
                    }
                }
                None => {}
            }
            self.andar_lousas(&ctx, agora);
            self.atualizar_titulo(&ctx);
            return;
        }

        // A apresentação ocupa a janela inteira: sem barra lateral, topo nem avisos
        // (a tela está sendo compartilhada); os avisos guardados aparecem ao sair.
        if self.apresentacao.is_some() {
            let mut pedido = None;
            egui::CentralPanel::default().frame(egui::Frame::new().fill(p.fundo)).show(ui, |ui| {
                if let Some(a) = &mut self.apresentacao {
                    a.pedidos = pedido::resumir(&self.modelo);
                    a.definir_tempo(ui.ctx(), self.perfil.as_ref().is_some_and(|p| p.tempo_agentes));
                    pedido = a.mostrar(ui, &mut self.favo, &self.modelo, agora);
                }
            });
            match pedido {
                Some(apresentacao::Pedido::Sair) => self.sair_da_apresentacao(&ctx, agora),
                Some(apresentacao::Pedido::AbrirTarefa(tarefa)) => {
                    self.sair_da_apresentacao(&ctx, agora);
                    self.abrir_tarefa(tarefa, None);
                }
                None => {}
            }
            self.andar_lousas(&ctx, agora);
            self.atualizar_titulo(&ctx);
            return;
        }

        // O palco da lousa também ocupa a janela inteira.
        if self.palco.is_some() {
            let mut pedido = None;
            egui::CentralPanel::default().frame(egui::Frame::new().fill(p.fundo)).show(ui, |ui| {
                if let Some((_, palco)) = &mut self.palco {
                    pedido = palco.mostrar(ui, &self.modelo, agora);
                }
            });
            match pedido {
                Some(lousa::palco::PedidoPalco::Sair) => self.sair_do_palco(&ctx),
                Some(lousa::palco::PedidoPalco::AbrirTarefa(tarefa)) => {
                    let dono = self.palco.as_ref().map(|(d, _)| *d);
                    self.sair_do_palco(&ctx);
                    self.abrir_tarefa(tarefa, None);
                    if let Some(d) = dono.filter(|d| d.workspace_id != 0) {
                        self.voltar_para = Some(Volta { tela: Destino::Lousa(d.workspace_id), escopo: self.escopo });
                    }
                }
                None => {}
            }
            self.andar_lousas(&ctx, agora);
            self.atualizar_titulo(&ctx);
            return;
        }

        // Abrir a tarefa conta como ver o erro: a abelha para de ficar bugada.
        if let Tela::Tarefa { id, .. } = self.tela
            && let Some(t) = self.modelo.tarefas.iter_mut().find(|t| t.id == id)
            && !t.erro_visto
        {
            t.marcar_erros_vistos();
        }

        // Na demonstração, "rodando" é a carga de teste; no uso normal, os agentes ativos.
        let rodando = !self.demo || self.carga != "parada";
        let no_escopo: std::collections::HashSet<i64> = self.projetos_no_escopo().iter().map(|p| p.id).collect();
        let base = abelha::estado_base(self.modelo.tarefas.iter().filter(|t| no_escopo.contains(&t.projeto_id)), rodando);
        let estado = self.abelha.atualizar(base, |p| no_escopo.contains(&p), agora);
        let linha = abelha::linha_de_estado(estado, self.modelo.tarefas.iter().filter(|t| no_escopo.contains(&t.projeto_id)));
        let filtro = self.filtro.as_deref();
        let resumo =
            quadro::resumir(self.modelo.tarefas.iter().filter(|t| no_escopo.contains(&t.projeto_id) && filtro.is_none_or(|b| t.branch == b)), &self.terminais);

        // O conteúdo vai num cartão solto da janela, encostado no trilho;
        // aberto, o painel do workspace é a parte esquerda do cartão.
        self.lateral.com_conteudo(!self.modelo.projetos.is_empty() || matches!(self.tela, Tela::Banco));
        let largura = self.lateral.largura(&ctx);
        // `cartao` é a parte do conteúdo; o desenho vai do trilho até a borda.
        let cartao = tema::rect_cartao_principal(janela, largura);
        tema::cartao_principal(ui.painter(), tema::rect_cartao_principal(janela, lateral::TRILHO));

        // Com o terminal em tela cheia, nem a barra lateral nem o topo.
        let cheio = self.terminal_cheio.ligado;
        let mut saida = lateral::Saida::default();
        if cheio {
            ui.painter().rect_filled(janela, CornerRadius::ZERO, p.fundo);
        } else {
            egui::Panel::left("lateral")
                .exact_size(largura)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new())
                .show(ui, |ui| saida = self.mostrar_lateral(ui, agora, &linha, rodando));
        }
        let caixa_abelha = saida.abelha;
        let abelha_clicada = self.tratar_lateral(saida.acoes, &ctx);
        if matches!(self.tela, Tela::Entrada(_)) {
            return;
        }

        // As margens de dentro dos painéis somam a distância do cartão até a janela.
        let m = tema::MARGEM_MOLDURA as i8;
        let com_faixa = self.faixa_nucleo(ui);
        if !cheio {
            egui::Panel::top("topo")
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20 + m, top: if com_faixa { 10 } else { 10 + m }, bottom: 10 }))
                .show(ui, |ui| self.topo(ui, agora, resumo));
        }

        // A saída do Play, embaixo, em todas as telas menos a tarefa (lá ela
        // fica na aba Navegador e Play: o terminal dos agentes não muda de tamanho).
        if self.play.painel.is_some() && !self.demo && !matches!(self.tela, Tela::Tarefa { .. }) {
            let mut aviso = None;
            let pode = self.pode_mudar();
            let bytes = self.bytes.clone();
            egui::Panel::bottom("play")
                .resizable(true)
                .default_size(260.0)
                .min_size(120.0)
                .show_separator_line(true)
                .frame(egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20 + m, top: 10, bottom: 12 + m }))
                .show(ui, |ui| aviso = self.play.mostrar_painel(ui, &bytes, pode));
            if let Some((tipo, texto)) = aviso {
                self.avisar(tipo, &texto, agora);
            }
        }

        let mut acoes = Vec::new();
        let mut acoes_linha = Vec::new();
        let mut acoes_lousa = None;
        let mut acoes_banco = Vec::new();
        let mut acoes_conversas = Vec::new();
        let mut acoes_visao = Vec::new();
        let margem = if cheio { egui::Margin::symmetric(8, 6) } else { egui::Margin { left: 20, right: 20 + m, top: 6, bottom: 16 + m } };
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(margem)).show(ui, |ui| {
            if !matches!(self.tela, Tela::Tarefa { .. }) {
                self.tarefa_na_tela = None;
            }
            match self.tela {
                Tela::Quadro if self.modelo.projetos.is_empty() && self.conexao == Conexao::Ligado => self.sem_projetos(ui),
                Tela::Quadro => {
                    self.barra(ui, agora, resumo);
                    // O nome do projeto aparece no cartão fora da visão de um projeto só.
                    let rotulos = self.escopo.projeto().is_none().then(|| rotulos_de_projeto(&self.modelo.projetos, &no_escopo));
                    let hoje = sistema::hoje();
                    let vista = quadro::Vista {
                        no_escopo: &no_escopo,
                        rotulos: rotulos.as_ref(),
                        filtro: self.filtro.as_deref(),
                        terminais: &self.terminais,
                        frases: &self.modelo.frases,
                        pode_mudar: self.pode_mudar(),
                        pode_criar: self.pode_criar(),
                        com_historico: !self.demo,
                        hoje: &hoje,
                    };
                    acoes = quadro::mostrar(ui, &mut self.quadro, &mut self.modelo.tarefas, &vista);
                }
                Tela::Conversas => {
                    self.barra(ui, agora, resumo);
                    ui.add_space(4.0);
                    let rotulos = self.escopo.projeto().is_none().then(|| rotulos_de_projeto(&self.modelo.projetos, &no_escopo));
                    let area = ui.available_rect_before_wrap();
                    let pode = self.pode_mudar();
                    let altura_caixa = self.compositor.altura();
                    let saida = self.conversas.mostrar(ui, area, &self.modelo.tarefas, &no_escopo, rotulos.as_ref(), pode, altura_caixa, agora, true);
                    acoes_conversas = saida.acoes;
                    // A caixa de mensagem é a do painel da tarefa, no lugar que a aba deu.
                    if let Some(caixa) = saida.caixa
                        && let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == caixa.tarefa)
                    {
                        let teclado_livre = self.dialogo.is_none() && !self.banco.modal_aberto() && self.apresentacao.is_none() && self.palco.is_none();
                        // Aqui o microfone aparece sempre: sem o ditado ligado, o clique abre os ajustes de voz.
                        let microfone = self.perfil.is_some().then(|| self.ditado.estado());
                        if let Some(envio) = self.compositor.mostrar(ui, caixa.rect, &t.agentes, caixa.foco, caixa.tarefa, teclado_livre, microfone) {
                            for agente in envio.destinos {
                                self.conversas.enviar(ui.ctx(), agente, envio.texto.clone());
                            }
                        }
                        if std::mem::take(&mut self.compositor.clicou_microfone) {
                            acoes_conversas.push(conversas::Acao::Microfone(caixa.tarefa));
                        }
                    }
                }
                Tela::Registro(aba) => {
                    self.barra(ui, agora, resumo);
                    let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
                    self.registro.conectado = self.pode_mudar();
                    self.registro.mostrar_tempo = self.perfil.as_ref().is_some_and(|p| p.tempo_agentes);
                    self.registro.montando = self.montando.clone();
                    if let Some(dono) = self.registro.lousa_da_reuniao.filter(|_| matches!(aba, registro::Aba::Daily | registro::Aba::Sprint)) {
                        // A lousa da reunião no lugar da página, até a borda do cartão.
                        let topo = ui.cursor().top();
                        let area = egui::Rect::from_min_max(egui::pos2(cartao.left() + 6.0, topo), cartao.max - egui::vec2(6.0, 6.0));
                        self.ancora_aviso = Some(area.center_bottom() - egui::vec2(0.0, 16.0));
                        acoes_lousa = Some((dono, self.mostrar_lousa(ui, area, dono, agora)));
                    } else {
                        // O conteúdo das páginas tem as próprias margens (24 nas laterais).
                        ui.add_space(4.0);
                        acoes_linha =
                            self.registro.mostrar(ui, aba, perfil, self.escopo.recorte(), &self.modelo.projetos, &self.modelo.tarefas, &self.modelo.frases);
                    }
                }
                Tela::Visao => {
                    let onde = match self.escopo {
                        Escopo::Perfil => "todos os projetos".to_string(),
                        _ => self
                            .modelo
                            .projetos
                            .iter()
                            .find(|p| no_escopo.contains(&p.id))
                            .map(|p| if self.escopo.projeto().is_some() { p.nome.clone() } else { p.workspace.clone() })
                            .unwrap_or_default(),
                    };
                    let hoje = sistema::hoje();
                    let vista = visao::Vista {
                        tarefas: self.modelo.tarefas.iter().filter(|t| no_escopo.contains(&t.projeto_id) && !t.conversa).collect(),
                        onde: &onde,
                        hoje: &hoje,
                        rodando,
                        pode_criar: self.pode_criar(),
                    };
                    acoes_visao = visao::mostrar(ui, &vista);
                }
                Tela::Tarefa { id, foco } => self.painel_tarefa(ui, id, foco, agora),
                Tela::Lousa(ws) => {
                    // A lousa ocupa o cartão abaixo do topo, sem as margens; 6 px
                    // para dentro, os cantos dela não passam da curva do cartão.
                    let topo = ui.max_rect().top() - 6.0;
                    let area = egui::Rect::from_min_max(egui::pos2(cartao.left() + 6.0, topo), cartao.max - egui::vec2(6.0, 6.0));
                    let dono = api::DonoLousa::workspace(ws);
                    // Os avisos da lousa ficam centrados nela, como na da tarefa.
                    self.ancora_aviso = Some(area.center_bottom() - egui::vec2(0.0, 16.0));
                    acoes_lousa = Some((dono, self.mostrar_lousa(ui, area, dono, agora)));
                }
                Tela::Conhecimento(ws) => {
                    let projetos: Vec<(i64, &str)> = self.modelo.projetos.iter().filter(|p| p.workspace_id == ws).map(|p| (p.id, p.nome.as_str())).collect();
                    match self.modelo.projetos.iter().find(|p| p.workspace_id == ws) {
                        Some(primeiro) => {
                            let cx = conhecimento::Contexto {
                                workspace: ws,
                                nome: &primeiro.workspace,
                                projetos,
                                automatico: primeiro.conhecimento_auto,
                                versao: self.modelo.versao_conhecimento,
                                pode: self.pode_mudar(),
                            };
                            self.conhecimento.mostrar(ui, &cx);
                        }
                        // O workspace saiu (o último projeto foi removido).
                        None => self.tela = Tela::Quadro,
                    }
                }
                Tela::Arquivos(ws) => self.tela_arquivos(ui, ws, agora),
                Tela::Rotinas(ws) => match self.modelo.projetos.iter().find(|p| p.workspace_id == ws) {
                    Some(primeiro) => {
                        let cx = rotinas::Contexto { nome: &primeiro.workspace, versao: self.modelo.versao_rotinas, pode: self.pode_mudar() };
                        self.rotinas.mostrar(ui, &cx);
                    }
                    None => self.tela = Tela::Quadro,
                },
                Tela::Banco => {
                    let modelo = &self.modelo;
                    let nomes = |agente: i64| {
                        modelo.tarefas.iter().flat_map(|t| &t.agentes).find(|a| a.id == agente).map_or_else(|| "Um agente".to_string(), |a| a.nome_com_papel())
                    };
                    let branch = |tarefa: i64| modelo.tarefas.iter().find(|t| t.id == tarefa).map(|t| t.branch.clone()).unwrap_or_default();
                    // O retrato do pedido limpa o estado de quem já saiu da fila.
                    self.pedidos_consulta.retain(|id, _| modelo.aprovacoes.iter().any(|a| a.id == *id));
                    let cx = banco::Contexto {
                        aprovacoes: &modelo.aprovacoes,
                        estados: &mut self.pedidos_consulta,
                        agentes: &nomes,
                        branch: &branch,
                        arvore_na_lateral: self.lateral.painel_visivel(ui.ctx()),
                    };
                    acoes_banco = self.banco.mostrar(ui, cx, agora);
                }
                Tela::Entrada(_) => {}
            }
        });
        for acao in acoes_visao {
            match acao {
                visao::Acao::AbrirTarefa(id) => self.abrir_tarefa(id, None),
                visao::Acao::Quadro => self.tela = Tela::Quadro,
                visao::Acao::Conversas => self.tela = Tela::Conversas,
                visao::Acao::Daily => self.tela = Tela::Registro(registro::Aba::Daily),
                visao::Acao::NovaTarefa => self.nova_tarefa(Coluna::Backlog),
                visao::Acao::NovaConversa => self.nova_conversa(),
            }
        }
        let mut respostas = Vec::new();
        for acao in acoes_conversas {
            match acao {
                conversas::Acao::NovaTarefa => self.nova_tarefa(Coluna::Backlog),
                conversas::Acao::NovaConversa => self.nova_conversa(),
                conversas::Acao::VirarTarefa(tarefa) => match api::virar_tarefa(tarefa) {
                    Ok(_) => self.avisar(TipoAviso::Neutro, "Agora é uma tarefa: está no Backlog do quadro", agora),
                    Err(e) => self.erro(format!("Não consegui virar tarefa: {e}"), agora),
                },
                conversas::Acao::NovoAgente { tarefa, retomar } => self.adicionar_agente(tarefa, retomar),
                conversas::Acao::Iniciar(agente) => self.iniciar_agente(agente, &ctx, agora),
                conversas::Acao::Parar(agente) => self.parar_agente(agente, agora),
                conversas::Acao::Apagar(tarefa) => {
                    if let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == tarefa) {
                        self.dialogo =
                            Some(Dialogo::RemoverTarefa { id: tarefa, titulo: t.titulo.clone(), copia: t.em_copia, conversa: t.conversa, erro: None });
                    }
                }
                conversas::Acao::AbrirTarefa(tarefa) => self.abrir_tarefa(tarefa, None),
                conversas::Acao::Microfone(tarefa) => self.microfone(tarefa, &ctx, agora),
            }
        }
        for acao in acoes_banco {
            match acao {
                banco::Acao::AbrirTarefa { tarefa, agente } => self.abrir_tarefa(tarefa, Some(agente)),
                banco::Acao::Avisar(tipo, texto) => self.avisar(tipo, texto, agora),
                banco::Acao::Responder { id, resposta } => respostas.push((id, resposta)),
            }
        }
        if matches!(self.tela, Tela::Banco) {
            self.responder_pedidos(&ctx, respostas);
            self.receber_respostas_pedido(agora);
        }
        for acao in acoes {
            match acao {
                quadro::Acao::AbrirTarefa(id) => self.abrir_tarefa(id, None),
                quadro::Acao::Moveu(id, coluna) => self.mover(id, coluna, &ctx, agora),
                quadro::Acao::NovaNaColuna(coluna) => self.nova_tarefa(coluna),
                quadro::Acao::VerHistorico => self.tela = Tela::Registro(registro::Aba::Historico),
                quadro::Acao::Renomear(id) => {
                    if let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == id) {
                        self.dialogo = Some(Dialogo::RenomearTarefa { id, titulo: t.titulo.clone(), original: t.titulo.clone(), erro: None });
                    }
                }
                quadro::Acao::Transferir(id) => {
                    if let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == id) {
                        let projetos = self.modelo.projetos.iter().filter(|p| p.id != t.projeto_id).cloned().collect();
                        self.dialogo = Some(Dialogo::TransferirTarefa(dialogos::TransferirTarefa {
                            id,
                            titulo: t.titulo.clone(),
                            projeto: t.projeto.clone(),
                            branch: t.branch.clone(),
                            copia: t.em_copia,
                            agentes: t.agentes.iter().map(|a| a.id).collect(),
                            projetos,
                            escolha: None,
                            erro: None,
                        }));
                    }
                }
                quadro::Acao::Remover(id) if self.demo => self.modelo.tarefas.retain(|t| t.id != id),
                quadro::Acao::Remover(id) => {
                    if let Some(t) = self.modelo.tarefas.iter().find(|t| t.id == id) {
                        self.dialogo = Some(Dialogo::RemoverTarefa { id, titulo: t.titulo.clone(), copia: t.em_copia, conversa: t.conversa, erro: None });
                    }
                }
            }
        }
        for acao in acoes_linha {
            match acao {
                registro::Acao::AbrirTarefa { tarefa, agente, lousa } => {
                    self.abrir_tarefa(tarefa, agente);
                    if lousa {
                        // O agente mexeu na lousa: a tarefa abre na Lousa, enquadrada no que ele pôs.
                        self.mudar_aba(tarefa, tarefa::Aba::Lousa, &ctx);
                        let dono = api::DonoLousa::tarefa(tarefa);
                        self.lousas.entry(dono).or_insert_with(|| lousa::Lousa::nova(&ctx, dono, agora)).enquadrar_agente = true;
                    }
                }
                registro::Acao::IrParaQuadro => self.tela = Tela::Quadro,
                registro::Acao::Reabrir(id) => self.reabrir(id, &ctx, agora),
                registro::Acao::Recorte(r) => self.mudar_escopo(Escopo::do_recorte(r)),
                registro::Acao::Avisar(tipo, texto) => self.avisar(tipo, texto, agora),
            }
        }
        if let Some((dono, acoes)) = acoes_lousa {
            self.tratar_lousa(dono, acoes, &ctx, agora);
        }
        if let Tela::Tarefa { .. } = self.tela {
            self.mostrar_popover_navegador(&ctx);
        } else {
            self.popover_navegador = None;
        }

        self.play.mostrar_dialogo(&ctx);
        let seguinte = self.dialogo_seguinte.take();
        if let Some(dialogo) = &mut self.dialogo {
            let perfil = self.perfil.as_ref().map_or(0, |p| p.id);
            let resultado = dialogo.mostrar(&ctx, perfil);
            // Fechado por uma tecla: a tela sem o diálogo precisa de mais um quadro.
            if !matches!(resultado, Resultado::Continua) {
                ctx.request_repaint();
            }
            match resultado {
                Resultado::Continua => {}
                // O resto chega pelos eventos do núcleo.
                Resultado::Fechar | Resultado::Mudou => self.dialogo = None,
                Resultado::PedirApagarWorkspace(ws) => self.pedir_apagar_workspace(ws),
                Resultado::WorkspaceApagado { id, nome, backup } => {
                    self.dialogo = None;
                    // Quem estava nele vai para todos os projetos.
                    let dentro = match self.escopo {
                        Escopo::Workspace(w) => w == id,
                        Escopo::Projeto(p) => self.modelo.projetos.iter().any(|x| x.id == p && x.workspace_id == id),
                        Escopo::Perfil => false,
                    } || matches!(self.tela, Tela::Lousa(w) | Tela::Conhecimento(w) | Tela::Rotinas(w) | Tela::Arquivos(w) if w == id);
                    if dentro {
                        self.mudar_escopo(Escopo::Perfil);
                        self.tela = Tela::Visao;
                    }
                    self.voltar_para = None;
                    let agora = ctx.input(|i| i.time);
                    let onde = if backup.is_empty() { String::new() } else { format!(" A cópia do banco ficou em {backup}.") };
                    self.avisar(TipoAviso::Neutro, format!("Workspace \"{nome}\" apagado.{onde}"), agora);
                }
                // A abelha fixa abre (é ela que ouve o nome) e a opção liga.
                Resultado::OuvirNome => {
                    let agora = ctx.input(|i| i.time);
                    self.fixar_abelha(true, agora);
                    if let Some(id) = self.perfil.as_ref().filter(|p| p.abelha_fixa).map(|p| p.id)
                        && let Err(e) = api::definir_voz(id, serde_json::json!({ "voz_nome": true }))
                    {
                        self.erro(format!("Não consegui ligar o ouvir o nome: {e}"), agora);
                    }
                }
                Resultado::Ditado(ligado) => {
                    if let Some(p) = self.perfil.as_mut() {
                        p.ditado = ligado;
                    }
                    self.ditado_mudou(ligado);
                    if ligado {
                        self.dialogo = None;
                    }
                }
                Resultado::ProjetoCriado(id) => {
                    self.dialogo = None;
                    self.mudar_escopo(Escopo::Projeto(id));
                }
                Resultado::ConversaCriada { tarefa, pasta } => {
                    // A conversa fica na tela das conversas e o agente abre nela.
                    self.tela = Tela::Conversas;
                    self.conversas.escolher(tarefa);
                    let opcoes = self.opcoes_de_agente();
                    self.dialogo = Some(Dialogo::NovoAgente(dialogos::NovoAgente::new(tarefa, pasta, opcoes, false)));
                }
                Resultado::AgenteCriado(agente) => {
                    self.dialogo = None;
                    self.agente_criado(*agente, &ctx);
                }
                Resultado::Capturar { agente, tarefa, nao_mostrar } => {
                    self.dialogo = None;
                    if nao_mostrar && let Some(perfil) = &mut self.perfil {
                        perfil.aviso_captura = false;
                        let _ = api::definir_aviso_captura(perfil.id, false);
                    }
                    self.captura = Some(Captura::Agendada { agente, tarefa, quadros: 1 });
                }
                Resultado::RemoverTarefa { id, titulo, copia } => {
                    let conversa = self.modelo.tarefas.iter().any(|t| t.id == id && t.conversa);
                    self.dialogo = Some(Dialogo::RemoverTarefa { id, titulo, copia, conversa, erro: None });
                }
                Resultado::HistoricoLimpo(agente) => {
                    self.dialogo = None;
                    self.compositor.historico_limpo(agente);
                    self.avisar(TipoAviso::Neutro, "Histórico de mensagens apagado", agora);
                }
                Resultado::FecharJanela => {
                    self.dialogo = None;
                    self.pode_fechar = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                // O núcleo encerra os agentes (cada um tem uns segundos para salvar) e desliga.
                Resultado::PararEFechar => {
                    self.dialogo = None;
                    self.pode_fechar = true;
                    self.ouvinte = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        if let Some(d) = seguinte {
            if self.dialogo.is_none() {
                self.dialogo = Some(d);
            }
            ctx.request_repaint();
        }

        if let Some(caixa) = caixa_abelha
            && self.falada.ligada()
        {
            let nome = self.abelha.nome.clone();
            self.falada.balao(&ctx, &nome, egui::pos2(caixa.right() + 20.0, caixa.bottom()), agora);
        }
        if self.abelha.resumo_aberto
            && let Some(caixa) = caixa_abelha
        {
            let ancora = egui::pos2(caixa.right() + 20.0, caixa.bottom());
            // Com os comandos ou a pergunta livre, dá para escrever à abelha no resumo.
            let rascunho = if self.falada.ligada() { Some(&mut self.falada.rascunho) } else { None };
            let (clicada, escreveu, area) = abelha::resumo(
                &ctx,
                &self.abelha.nome,
                ancora,
                &self.modelo.tarefas,
                |p| no_escopo.contains(&p),
                &self.abelha.conclusoes,
                rodando,
                agora,
                rascunho,
            );
            if escreveu {
                self.abelha.resumo_aberto = false;
                self.falada.escrever(agora);
            } else if let Some((tarefa, agente)) = clicada {
                self.abrir_tarefa(tarefa, agente);
            } else if area.clicked_elsewhere() && !abelha_clicada {
                self.abelha.resumo_aberto = false;
            }
        }
        self.andar_captura(&ctx);
        self.andar_lousas(&ctx, agora);
        self.mostrar_aviso(&ctx, agora);
        self.atualizar_titulo(&ctx);
    }
}

/// Avisa o núcleo, numa thread, se a tela mostra algo compartilhável e onde
/// o navegador deve abrir.
fn avisar_apresentando(perfil: i64, ativo: bool, geometria: Option<[i32; 4]>) {
    std::thread::spawn(move || {
        if let Err(e) = api::apresentando(perfil, ativo, geometria) {
            eprintln!("avisando a tela ao núcleo: {e}");
        }
    });
}

/// O vizinho de `atual` na lista, `passo` adiante (1) ou atrás (-1), dando a volta.
fn vizinho(lista: &[i64], atual: i64, passo: isize) -> Option<i64> {
    let n = lista.len() as isize;
    if n == 0 {
        return None;
    }
    let i = lista.iter().position(|x| *x == atual).map_or(if passo > 0 { -1 } else { 0 }, |i| i as isize);
    Some(lista[(i + passo).rem_euclid(n) as usize])
}

fn main() -> eframe::Result {
    // O núcleo é iniciado antes da janela; se não der, a tela abre e mostra o motivo.
    let problema = canal::garantir_nucleo().err().map(|e| format!("Núcleo: {e}"));
    if let Some(a) = &problema {
        eprintln!("{a}");
    }
    // COLMEIA_TAMANHO=1280x720 abre a janela nesse tamanho (para conferir telas menores).
    let tamanho = std::env::var("COLMEIA_TAMANHO")
        .ok()
        .and_then(|v| v.split_once('x').and_then(|(l, a)| Some([l.trim().parse::<f32>().ok()?, a.trim().parse::<f32>().ok()?])))
        .filter(|[l, a]| *l >= 640.0 && *a >= 480.0)
        .unwrap_or([1600.0, 900.0]);
    // O ícone da janela é a placa da logo em 64 px (a mesma do atalho).
    let icone = eframe::icon_data::from_png_bytes(include_bytes!("../../packaging/colmeia-64.png")).unwrap_or_default();
    let viewport = egui::ViewportBuilder::default().with_title("Colmeia").with_inner_size(tamanho).with_icon(Arc::new(icone));
    let opcoes = eframe::NativeOptions { viewport, ..Default::default() };
    let pedido = PedidoDeAbertura::da_linha(std::env::args().skip(1));
    eframe::run_native("colmeia", opcoes, Box::new(move |cc| Ok(Box::new(Colmeia::new(cc, problema, pedido)))))
}

/// `--perfil N [--tarefa M [--agente A] [--ditar]]`: a abelha fixa abre a
/// Colmeia já numa tarefa quando não há janela aberta (com o ditado ligado,
/// no "responder" falado). O resto é ignorado.
#[derive(Default, Debug, PartialEq)]
struct PedidoDeAbertura {
    perfil: Option<i64>,
    tarefa: Option<i64>,
    agente: Option<i64>,
    ditar: bool,
}

impl PedidoDeAbertura {
    fn da_linha(argumentos: impl Iterator<Item = String>) -> Self {
        let mut pedido = PedidoDeAbertura::default();
        let mut argumentos = argumentos.peekable();
        while let Some(a) = argumentos.next() {
            let campo = match a.as_str() {
                "--perfil" => &mut pedido.perfil,
                "--tarefa" => &mut pedido.tarefa,
                "--agente" => &mut pedido.agente,
                "--ditar" => {
                    pedido.ditar = true;
                    continue;
                }
                _ => continue,
            };
            *campo = argumentos.next_if(|v| v.parse::<i64>().is_ok_and(|n| n > 0)).and_then(|v| v.parse().ok());
        }
        if pedido.perfil.is_none() {
            return PedidoDeAbertura::default();
        }
        if pedido.tarefa.is_none() {
            pedido.agente = None;
            pedido.ditar = false;
        }
        pedido
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const PECAS: PecasBarra = PecasBarra { apresentar: 120.0, copiar: 110.0, mais: 48.0, caixa: 220.0, caixa_curta: 160.0 };

    #[test]
    fn alt_seta_da_a_volta_nos_terminais() {
        assert_eq!(vizinho(&[4, 7, 9], 7, 1), Some(9));
        assert_eq!(vizinho(&[4, 7, 9], 9, 1), Some(4));
        assert_eq!(vizinho(&[4, 7, 9], 4, -1), Some(9));
        assert_eq!(vizinho(&[4, 7, 9], 1, 1), Some(4));
        assert_eq!(vizinho(&[4, 7, 9], 1, -1), Some(9));
        assert_eq!(vizinho(&[], 1, 1), None);
    }

    #[test]
    fn pedido_de_abertura_pela_linha_de_comando() {
        let ler = |linha: &str| PedidoDeAbertura::da_linha(linha.split_whitespace().map(String::from));
        assert_eq!(ler("--perfil 2 --tarefa 7 --agente 3"), PedidoDeAbertura { perfil: Some(2), tarefa: Some(7), agente: Some(3), ditar: false });
        assert_eq!(ler("--perfil 2"), PedidoDeAbertura { perfil: Some(2), tarefa: None, agente: None, ditar: false });
        // Sem perfil, nada; agente sem tarefa, só o perfil; números estranhos são ignorados.
        assert_eq!(ler("--tarefa 7"), PedidoDeAbertura::default());
        assert_eq!(ler("--perfil 2 --agente 3"), PedidoDeAbertura { perfil: Some(2), tarefa: None, agente: None, ditar: false });
        assert_eq!(ler("--perfil -1 --tarefa x"), PedidoDeAbertura::default());
        assert_eq!(ler("--perfil 2 --tarefa --agente 3"), PedidoDeAbertura { perfil: Some(2), tarefa: None, agente: None, ditar: false });
        assert_eq!(ler(""), PedidoDeAbertura::default());
        assert_eq!(ler("--perfil 2 --tarefa 7 --agente 3 --ditar"), PedidoDeAbertura { perfil: Some(2), tarefa: Some(7), agente: Some(3), ditar: true });
        assert_eq!(ler("--perfil 2 --ditar"), PedidoDeAbertura { perfil: Some(2), tarefa: None, agente: None, ditar: false });
    }

    #[test]
    fn barra_do_registro_nunca_cobre_o_chip_ver() {
        // Larga: tudo na barra, o chip inteiro.
        let a = arranjar_barra(false, false, true, true, PECAS, 900.0, 200.0);
        assert_eq!((a.caixa.is_some(), a.copiar, a.mais), (true, true, false));
        // Meia tela: a caixa vai para o "⋯" (que aparece também na daily).
        let a = arranjar_barra(false, false, true, true, PECAS, 450.0, 200.0);
        assert_eq!((a.caixa, a.copiar, a.mais), (None, true, true));
        assert!(450.0 - a.largura >= CHIP_VER_MINIMO);
        // Mais estreita: "Copiar texto" também vai para o "⋯".
        let a = arranjar_barra(false, true, true, true, PECAS, 330.0, 200.0);
        assert_eq!((a.caixa, a.copiar, a.mais), (None, false, true));
        assert!(330.0 - a.largura >= CHIP_VER_MINIMO);
        // Na sprint o "⋯" está sempre lá.
        assert!(arranjar_barra(false, true, true, true, PECAS, 2000.0, 200.0).mais);
        // Linha do tempo: o rótulo curto antes de ir para o "⋯".
        assert_eq!(arranjar_barra(true, false, false, false, PECAS, 380.0, 200.0).caixa, Some("Mostrar tempo dos agentes"));
        assert_eq!(arranjar_barra(true, false, false, false, PECAS, 330.0, 200.0).caixa, Some("Tempo dos agentes"));
        let a = arranjar_barra(true, false, false, false, PECAS, 250.0, 200.0);
        assert_eq!((a.caixa, a.mais), (None, true));
    }

    #[test]
    fn rotulo_do_projeto_no_quadro_diz_o_workspace_quando_o_nome_se_repete() {
        let projeto = |id: i64, nome: &str, ws: &str| Projeto {
            id,
            nome: nome.into(),
            workspace_id: 0,
            workspace: ws.into(),
            caminho: String::new(),
            sem_git: false,
            branch_padrao: String::new(),
            ..Default::default()
        };
        let projetos = vec![projeto(1, "loja-web", "estudos"), projeto(2, "loja-web", "trabalho-x"), projeto(3, "pedidos-api", "trabalho-x")];
        let todos: HashSet<i64> = [1, 2, 3].into();
        let r = rotulos_de_projeto(&projetos, &todos);
        assert_eq!(r[&1], "estudos · loja-web");
        assert_eq!(r[&2], "trabalho-x · loja-web");
        assert_eq!(r[&3], "pedidos-api");
        // No workspace trabalho-x o nome não se repete.
        let r = rotulos_de_projeto(&projetos, &[2, 3].into());
        assert_eq!(r[&2], "loja-web");
    }
}
