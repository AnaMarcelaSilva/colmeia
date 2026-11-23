//! As fotos das telas: cada teste desenha uma tela com dados fictícios num
//! harness do egui (egui_kittest) e grava o PNG em `app/tests/fotos/`.
//! Rodar `scripts/fotos.sh` depois de mexer numa tela e olhar as imagens
//! das telas tocadas; `UPDATE_SNAPSHOTS=true` grava as novas por cima.
//! Sem o núcleo: as imagens dos anexos ficam em branco, o resto é real.

use std::collections::HashSet;

use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotOptions};

use crate::dados::{AgenteTela, Coluna, EstadoAgente, Tarefa};
use crate::{api, arquivos, compositor, conversas, registro, tema};

/// Um slide da daily com a montagem pronta.
#[allow(clippy::too_many_arguments)]
fn slide(
    id: i64,
    titulo: &str,
    coluna: &str,
    grupo: &str,
    projeto: &str,
    secao_id: i64,
    topico: &str,
    frase: &str,
    cartoes: &[(&str, &str)],
    apresentada: bool,
) -> api::Slide {
    api::Slide {
        tarefa_id: id,
        titulo: titulo.into(),
        projeto: projeto.into(),
        coluna: coluna.into(),
        grupo: grupo.into(),
        criada_em: "2026-11-12".into(),
        concluida_em: if coluna == "concluido" { "2026-11-16".into() } else { String::new() },
        secao: projeto.into(),
        secao_id,
        partes: vec!["Hoje".into()],
        nota: frase.into(),
        apresentada,
        montagem: Some(api::Montagem {
            tarefa_id: id,
            topico: topico.into(),
            frase: frase.into(),
            cartoes: cartoes.iter().map(|(t, x)| api::Cartao { titulo: t.to_string(), texto: x.to_string(), ..Default::default() }).collect(),
            origem: "simples".into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A daily fictícia: dois projetos, seis tarefas, duas já apresentadas.
pub(crate) fn deck_daily() -> api::Deck {
    api::Deck {
        tipo: "daily".into(),
        titulo: "Daily · segunda, 16 de novembro".into(),
        periodo: "só hoje · todos os projetos · 2 projetos".into(),
        chave_nota: "2026-11-16".into(),
        apresentadas: 2,
        slides: vec![
            slide(
                76,
                "Botão para a reabertura ao ler comanda finalizada",
                "concluido",
                "concluidas",
                "loja-web",
                2,
                "Reabertura de comanda",
                "Ao ler uma comanda já finalizada, aparece um botão para reabrir a comanda.",
                &[
                    ("O que mudou", "Ao ler uma comanda já finalizada, aparece um botão para reabrir a comanda em vez da mensagem de erro."),
                    ("Endpoint novo", "PUT /comandas/{id}/reabrir na API em Go. Volta a comanda para \"aberta\" e grava quem reabriu e quando."),
                    ("Como testou", "Comanda fechada, reaberta pelo botão, item novo lançado e fechada de novo."),
                ],
                true,
            ),
            slide(
                77,
                "Mostrar a mesa no resumo da comanda",
                "concluido",
                "concluidas",
                "loja-web",
                2,
                "Mesa no resumo",
                "O resumo da comanda com a conta já impressa passa a mostrar a mesa no título.",
                &[
                    ("O que mudou", "O resumo mostra a mesa no título, como \"Itens · Mesa 5\"."),
                    ("De onde vem", "O número vem do campo mesa_id que a comanda já tinha."),
                ],
                true,
            ),
            slide(
                78,
                "Transferir comanda inteira para outra mesa",
                "concluido",
                "concluidas",
                "loja-web",
                2,
                "Transferência de comanda",
                "A comanda inteira agora pode ir para uma comanda nova da mesma mesa, e a mesa continua em atendimento.",
                &[
                    ("O que mudou", "A comanda inteira pode ir para uma comanda nova da mesma mesa."),
                    ("Sintoma e causa", "Ao transferir, a mesa ficava \"livre\" por um instante. A rotina fechava a mesa antes de abrir a comanda nova."),
                    (
                        "Como funciona",
                        "1. O operador escolhe Transferir na comanda.\n2. A API em Go cria a comanda nova na mesma mesa.\n3. Os itens mudam de comanda numa transação só.",
                    ),
                    ("Falta", "Subir para homologação e avisar o cliente."),
                ],
                false,
            ),
            slide(
                62,
                "Enviar para produção sem conferência",
                "concluido",
                "concluidas",
                "api-pedidos",
                1,
                "Produção sem conferência",
                "Um parâmetro novo manda o pedido direto para a produção, sem a tela de conferência.",
                &[
                    ("O que mudou", "Novo parâmetro \"Enviar para produção sem conferência\". Ligado, o Preparar manda direto."),
                    ("Onde fica", "Coluna nova producao_sem_conferencia na tabela de parâmetros da loja e o campo na tela de Configurações em React."),
                ],
                false,
            ),
            slide(
                80,
                "Endereço do cliente no pedido da loja",
                "trabalhando",
                "trabalhando",
                "api-pedidos",
                1,
                "Endereço no pedido",
                "Em andamento: o pedido da loja passa a trazer o endereço do cliente para a entrega.",
                &[
                    ("Onde está", "A API em Go já devolve o endereço no GET /pedidos/{id}. Falta a tela."),
                    ("Falta", "Mostrar o endereço no card do pedido e no cupom da entrega."),
                ],
                false,
            ),
            slide(
                88,
                "Travar quantidade acima do estoque",
                "aguardando",
                "aguardando",
                "api-pedidos",
                1,
                "Trava de estoque",
                "Esperando uma resposta: a trava vale para todos os itens ou só para os que controlam estoque?",
                &[("Onde está", "O agente perguntou se a trava vale para todos os itens ou só para os que controlam estoque.")],
                false,
            ),
        ],
        ..Default::default()
    }
}

/// O harness com as fontes e o tema da Colmeia. O primeiro quadro (o que o
/// harness roda ao nascer) só instala as fontes; a tela é desenhada a
/// partir do segundo, já com elas.
fn harness(largura: f32, altura: f32, mut tela: impl FnMut(&mut egui::Ui) + 'static) -> Harness<'static> {
    let mut pronto = false;
    let mut h = Harness::builder().with_size(egui::vec2(largura, altura)).with_theme(egui::Theme::Dark).build_ui(move |ui| {
        if !pronto {
            tema::instalar(ui.ctx());
            tema::Escolha::Escuro.aplicar(ui.ctx());
            pronto = true;
            return;
        }
        tela(ui);
    });
    // Passos contados: uma caixa de mensagem com o cursor piscando pede
    // quadros sem parar, e `run()` desistiria.
    for _ in 0..3 {
        h.step();
    }
    h
}

/// Grava a foto em app/tests/fotos/<nome>.png.
fn foto(h: &mut Harness<'_>, nome: &str) {
    h.snapshot_options(nome, &SnapshotOptions::default().output_path("tests/fotos"));
}

#[test]
fn daily_leitor() {
    let mut r = registro::Registro::de_teste(1, api::Recorte::Perfil, Some(deck_daily()), None);
    let mut h = harness(1600.0, 900.0, move |ui| {
        r.mostrar(ui, registro::Aba::Daily, 1, api::Recorte::Perfil, &[], &[], &HashSet::new());
    });
    foto(&mut h, "daily-leitor");
}

#[test]
fn daily_leitor_tela_cheia() {
    let mut r = registro::Registro::de_teste(1, api::Recorte::Perfil, Some(deck_daily()), None);
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        r.mostrar_cheio(ui, registro::Aba::Daily, 1, api::Recorte::Perfil);
    });
    foto(&mut h, "daily-leitor-tela-cheia");
}

/// O clique pelo nome estável do item (como a Key dos widget tests do
/// Flutter): a tarefa 62 vira a escolhida e o painel troca.
#[test]
fn daily_leitor_escolhe_pelo_nome() {
    let mut r = registro::Registro::de_teste(1, api::Recorte::Perfil, Some(deck_daily()), None);
    let mut h = harness(1600.0, 900.0, move |ui| {
        r.mostrar(ui, registro::Aba::Daily, 1, api::Recorte::Perfil, &[], &[], &HashSet::new());
    });
    h.get_by_label("tarefa 62").click();
    h.run();
    foto(&mut h, "daily-leitor-escolhida");
}

#[test]
fn sprint_leitor() {
    let mut deck = deck_daily();
    deck.tipo = "sprint".into();
    deck.titulo = "Sprint · 14/11 a 18/11".into();
    deck.periodo = "5 dias · todos os projetos · 2 projetos".into();
    deck.chave_nota = "2026-11-14..2026-11-18".into();
    deck.sprint_id = 3;
    deck.assuntos =
        vec![api::Assunto { id: 1, nome: "Comandas".into(), ..Default::default() }, api::Assunto { id: 2, nome: "Pedidos".into(), ..Default::default() }];
    for s in &mut deck.slides {
        s.assunto_id = if s.secao_id == 2 { 1 } else { 2 };
    }
    let mut r = registro::Registro::de_teste(1, api::Recorte::Perfil, None, Some(deck));
    let mut h = harness(1600.0, 900.0, move |ui| {
        r.mostrar(ui, registro::Aba::Sprint, 1, api::Recorte::Perfil, &[], &[], &HashSet::new());
    });
    foto(&mut h, "sprint-leitor");
}

/// Uma tarefa fictícia para a lista das conversas.
fn tarefa_ficticia(id: i64, titulo: &str, projeto: i64, coluna: Coluna, agente: Option<(bool, EstadoAgente, &str)>) -> Tarefa {
    let agentes = agente
        .map(|(ativo, estado, motivo)| AgenteTela {
            id: id * 10,
            ferramenta: "claude".into(),
            papel: "dev".into(),
            ativo,
            estado,
            motivo: motivo.into(),
            desde: "14:32".into(),
            desde_em: String::new(),
            fim: None,
            erro_visto: false,
        })
        .into_iter()
        .collect();
    let mut t = Tarefa {
        id,
        projeto_id: projeto,
        projeto: if projeto == 1 { "loja-web".into() } else { "api-pedidos".into() },
        titulo: titulo.into(),
        coluna,
        coluna_auto: false,
        concluida_dia: String::new(),
        branch: format!("feat/tarefa-{id}"),
        pasta: "/home/ana/projetos/loja-web".into(),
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

/// As tarefas fictícias das conversas: duas esperam você, uma com agente
/// rodando, duas paradas e duas concluídas, em dois projetos.
fn tarefas_ficticias() -> Vec<Tarefa> {
    vec![
        tarefa_ficticia(61, "Cadastro de endereço com CEP", 1, Coluna::Trabalhando, Some((true, EstadoAgente::Aguardando, "aprovacao"))),
        tarefa_ficticia(62, "Corrigir desconto do cupom", 1, Coluna::Trabalhando, Some((true, EstadoAgente::Trabalhando, ""))),
        tarefa_ficticia(63, "Paginação na lista de pedidos", 2, Coluna::AguardandoVoce, Some((true, EstadoAgente::Aguardando, "prompt"))),
        tarefa_ficticia(64, "Webhook de pagamento aprovado", 2, Coluna::Revisao, Some((false, EstadoAgente::Ocioso, ""))),
        tarefa_ficticia(65, "Ícones da vitrine", 1, Coluna::Backlog, None),
        tarefa_ficticia(66, "Tabela de frete no banco", 2, Coluna::Concluido, Some((false, EstadoAgente::Ocioso, ""))),
        tarefa_ficticia(67, "Resumo de canais e select", 1, Coluna::Concluido, None),
    ]
}

/// As linhas do terminal de um Claude Code numa conversa curta, com uma
/// pergunta aberta no fim.
fn linhas_ficticias() -> Vec<String> {
    [
        "> Corrija o desconto do cupom: o total fica negativo quando o cupom vale mais que a compra",
        "",
        "⏺ Vou olhar como o desconto é aplicado antes de mudar.",
        "",
        "⏺ Read(src/carrinho/desconto.ts)",
        "  ⎿ Read 64 lines",
        "⏺ Grep(\"aplicarCupom\")",
        "  ⎿ 3 matches",
        "",
        "⏺ Achei. O `aplicarCupom` subtrai o valor do cupom sem limite, então um cupom de R$ 50 numa compra de R$ 30 deixa o total em −20.",
        "",
        "  O que vou fazer",
        "  - limitar o desconto ao subtotal em `aplicarCupom`",
        "  - cobrir o caso no teste `desconto.test.ts`",
        "  - avisar na tela quando o cupom sobra",
        "",
        "  │ Caso │ Antes │ Depois │",
        "  ├",
        "  │ cupom R$ 50 em R$ 30 │ −20 │ 0 │",
        "  │ cupom R$ 10 em R$ 30 │ 20 │ 20 │",
        "",
        "⏺ Edit(src/carrinho/desconto.ts)",
        "  ⎿ Updated src/carrinho/desconto.ts with 4 additions and 1 removal",
        "",
        "╭──────────────────────────────────────────────╮",
        "│ Bash command                                  │",
        "│ npm test -- desconto                          │",
        "│ Do you want to proceed?                       │",
        "│ ❯ 1. Yes                                      │",
        "│   2. Yes, and don't ask again this session    │",
        "│   3. No, and tell Claude what to do differently │",
        "╰──────────────────────────────────────────────╯",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

#[test]
fn conversas_lista_e_conversa() {
    let tarefas = tarefas_ficticias();
    let no_escopo: HashSet<i64> = [1, 2].into_iter().collect();
    let rotulos: std::collections::HashMap<i64, String> = [(1, "loja-web".to_string()), (2, "api-pedidos".to_string())].into_iter().collect();
    let mut c = conversas::Conversas::de_teste(62, 620, linhas_ficticias(), true);
    let mut caixa = compositor::Compositor::default();
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let area = ui.max_rect().shrink(20.0);
        let saida = c.mostrar(ui, area, &tarefas, &no_escopo, Some(&rotulos), true, caixa.altura(), 0.0, true);
        if let Some(cx) = saida.caixa
            && let Some(t) = tarefas.iter().find(|t| t.id == cx.tarefa)
        {
            caixa.mostrar(ui, cx.rect, &t.agentes, cx.foco, cx.tarefa, true, None);
        }
    });
    foto(&mut h, "conversas");
}

#[test]
fn conversas_sem_agente() {
    let tarefas = tarefas_ficticias();
    let no_escopo: HashSet<i64> = [1, 2].into_iter().collect();
    let mut c = conversas::Conversas::de_teste(65, 0, Vec::new(), false);
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let area = ui.max_rect().shrink(20.0);
        c.mostrar(ui, area, &tarefas, &no_escopo, None, true, 78.0, 0.0, false);
    });
    foto(&mut h, "conversas-sem-agente");
}

#[test]
fn tarefa_arquivos_comeco() {
    let entrada = |nome: &str, pasta: bool, bytes: u64| api::Entrada { nome: nome.into(), pasta, link: false, ignorada: false, bytes, sensivel: false };
    let raiz = api::ListaArquivos {
        entradas: vec![entrada("src", true, 0), entrada("tests", true, 0), entrada("package.json", false, 812), entrada("README.md", false, 1930)],
        mais: false,
    };
    let mudanca = |caminho: &str, estado: &str, mais: usize, menos: usize| api::Mudanca { caminho: caminho.into(), estado: estado.into(), mais, menos, binario: false };
    let mudancas = api::Mudancas {
        base: "main".into(),
        arquivos: vec![mudanca("src/carrinho/desconto.ts", "M", 4, 1), mudanca("src/carrinho/desconto.test.ts", "M", 18, 0), mudanca("src/telas/Cupom.tsx", "A", 40, 0)],
        mais: false,
    };
    let mut aba = arquivos::AbaArquivos::de_teste(api::Origem::Tarefa(62), raiz, mudancas);
    let lugares = vec![
        arquivos::Lugar { origem: api::Origem::Tarefa(62), nome: "Esta tarefa (a cópia dela)".into(), pasta: "/home/voce/projetos/loja-web-62".into() },
        arquivos::Lugar { origem: api::Origem::Projeto(1), nome: "loja-web inteiro".into(), pasta: "/home/voce/projetos/loja-web".into() },
        arquivos::Lugar { origem: api::Origem::Projeto(2), nome: "api-pedidos".into(), pasta: "/home/voce/projetos/api-pedidos".into() },
    ];
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        aba.mostrar(ui, ui.max_rect().shrink(20.0), &lugares, None);
    });
    foto(&mut h, "tarefa-arquivos-comeco");
}
