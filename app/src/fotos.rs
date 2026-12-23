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
use crate::plano::{self, Modo, Planos};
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
    // As fotos são gravadas no Linux; o Windows suaviza a borda das letras de
    // outro jeito e algumas dezenas de pixels mudam sem nada ter mudado.
    let tolerados = if cfg!(windows) { 100 } else { 0 };
    let opcoes = SnapshotOptions::default().output_path("tests/fotos").max_failed_pixels(tolerados);
    h.snapshot_options(nome, &opcoes);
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

/// A Aparência do rodapé aberta: o tema, a força do favo e os cartões
/// sólidos, sem sair da tela cheia.
#[test]
fn daily_leitor_aparencia() {
    let mut r = registro::Registro::de_teste(1, api::Recorte::Perfil, Some(deck_daily()), None);
    let mut favo = tema::Favo::default();
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        favo.desenhar(ui.painter(), ui.max_rect());
        r.mostrar_cheio(ui, registro::Aba::Daily, 1, api::Recorte::Perfil);
    });
    h.get_by_label("aparencia do leitor").click();
    h.run();
    foto(&mut h, "daily-leitor-aparencia");
}

/// Uma seção com imagem ligada: a galeria mostra a imagem dela, o cartão
/// acende com o ícone e a contagem, e embaixo da galeria fica a seção da
/// imagem para ligar ou desligar.
#[test]
fn daily_leitor_imagem_ligada_a_secao() {
    let mut deck = deck_daily();
    let s = deck.slides.iter_mut().find(|s| s.tarefa_id == 78).unwrap();
    s.anexos = vec![
        api::AnexoSlide { id: 501, tipo: "imagem".into(), nome: "transferir.png".into(), largura: 1200, altura: 800, ..Default::default() },
        api::AnexoSlide { id: 502, tipo: "imagem".into(), nome: "mesa-livre.png".into(), largura: 1200, altura: 800, ..Default::default() },
    ];
    let m = s.montagem.as_mut().unwrap();
    m.cartoes[2].imagens = vec![501];
    m.cartoes[1].imagens = vec![502];
    let mut r = registro::Registro::de_teste(1, api::Recorte::Perfil, Some(deck), None);
    r.conectado = true;
    let mut carregadas = false;
    let mut h = harness(1600.0, 900.0, move |ui| {
        if !carregadas {
            r.imagem_de_teste(ui.ctx(), 501, tela_ficticia(false));
            r.imagem_de_teste(ui.ctx(), 502, tela_ficticia(true));
            carregadas = true;
        }
        r.mostrar(ui, registro::Aba::Daily, 1, api::Recorte::Perfil, &[], &[], &HashSet::new());
    });
    h.get_by_label("tarefa 78").click();
    h.run();
    // Abre na imagem da primeira seção com imagem (Sintoma e causa).
    foto(&mut h, "daily-leitor-imagem-ligada");
    // Clicar em outra seção leva a galeria até a imagem dela.
    h.get_by_label("seção Como funciona").click();
    h.run();
    foto(&mut h, "daily-leitor-imagem-ligada-clique");
    // O menu embaixo da imagem liga ou desliga a imagem de cada seção.
    h.get_by_label("Seção: Como funciona").click();
    h.run();
    foto(&mut h, "daily-leitor-imagem-ligada-menu");
}

/// Uma captura de tela fictícia para a galeria: um mapa de mesas (com a
/// mesa "livre" marcada) ou a janela de transferir a comanda.
fn tela_ficticia(mesas: bool) -> egui::ColorImage {
    let (l, a) = (1200usize, 800usize);
    let mut px = vec![egui::Color32::from_rgb(24, 24, 32); l * a];
    let mut ret = |x0: usize, y0: usize, x1: usize, y1: usize, c: egui::Color32| {
        for y in y0..y1.min(a) {
            for x in x0..x1.min(l) {
                px[y * l + x] = c;
            }
        }
    };
    ret(0, 0, l, 70, egui::Color32::from_rgb(38, 38, 52));
    ret(30, 22, 260, 48, egui::Color32::from_rgb(90, 90, 120));
    if mesas {
        for i in 0..8 {
            let (cx, cy) = (80 + (i % 4) * 270, 140 + (i / 4) * 300);
            let c = if i == 5 { egui::Color32::from_rgb(60, 170, 110) } else { egui::Color32::from_rgb(170, 80, 80) };
            ret(cx, cy, cx + 220, cy + 220, c);
            ret(cx + 20, cy + 170, cx + 200, cy + 196, egui::Color32::from_rgb(240, 240, 240));
        }
    } else {
        ret(0, 70, l, a, egui::Color32::from_rgb(18, 18, 24));
        ret(300, 180, 900, 620, egui::Color32::from_rgb(44, 44, 60));
        ret(340, 220, 700, 256, egui::Color32::from_rgb(230, 230, 240));
        for i in 0..3 {
            ret(340, 300 + i * 70, 860, 350 + i * 70, egui::Color32::from_rgb(64, 64, 84));
        }
        ret(640, 540, 860, 590, egui::Color32::from_rgb(124, 92, 230));
    }
    egui::ColorImage::new([l, a], px)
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
        conversa: false,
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
        "",
        "✻ Churned for 8s · done 8:43",
        "",
        "────────────────────────────────────────────────────────────",
        " Bash command",
        " Tip: auto mode handles these prompts for you",
        " Roda os testes do desconto",
        "╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        " npm test -- desconto 2>&1 | tail -20",
        "╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        " A variable in this command can't be checked before it runs",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. Yes, and don't ask again this session",
        "   3. No, and tell Claude what to do differently",
        "",
        " Esc to cancel · Tab to amend",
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
            caixa.mostrar(ui, cx.rect, &t.agentes, cx.foco, cx.tarefa, true, Some(crate::voz::Estado::Parado));
        }
    });
    foto(&mut h, "conversas");
    // O clique direito na lista: parar o agente ou apagar.
    h.get_by_label("conversa Corrigir desconto do cupom").click_secondary();
    h.run_steps(3);
    foto(&mut h, "conversas-menu");
}

/// A conversa lida da sessão do Claude Code: as mensagens inteiras (sem as
/// quebras do terminal), com lista, tabela e código, as ferramentas em
/// grupo e, do terminal, só o andamento de agora.
#[test]
fn conversas_da_sessao() {
    let tarefas = tarefas_ficticias();
    let no_escopo: HashSet<i64> = [1, 2].into_iter().collect();
    let m = |tipo: &str, texto: &str, nome: &str, argumento: &str| api::MensagemSessao {
        tipo: tipo.into(),
        texto: texto.into(),
        nome: nome.into(),
        argumento: argumento.into(),
        hora: "11:24".into(),
    };
    let sessao = vec![
        m("voce", "O cupom de R$ 50 numa compra de R$ 30 deixa o total negativo. Consegue ver?", "", ""),
        m("ferramenta", "", "Read", "src/carrinho/desconto.ts"),
        m("ferramenta", "", "Grep", "aplicarCupom"),
        m("ferramenta", "", "Bash", "npm test -- desconto"),
        m(
            "agente",
            "Achei. O `aplicarCupom` subtrai o valor do cupom sem limite, então um cupom de R$ 50 numa compra de R$ 30 deixa o total em −20, e o pagamento recusa o pedido.\n\n## O que vou fazer\n\n- limitar o desconto ao subtotal em `aplicarCupom`;\n- cobrir o caso no teste `desconto.test.ts`;\n- avisar na tela quando o cupom sobra.\n\n| Caso | Antes | Depois |\n|---|---|---|\n| cupom R$ 50 em R$ 30 | −20 | 0 |\n| cupom R$ 10 em R$ 30 | 20 | 20 |\n\nPara conferir:\n\n```\nnpm test -- desconto\n```",
            "",
            "",
        ),
        m("voce", "pode seguir", "", ""),
        m("ferramenta", "", "Edit", "src/carrinho/desconto.ts"),
    ];
    let linhas: Vec<String> = ["✻ Moonwalking… (44s · ↓ 1.2k tokens)"].into_iter().map(String::from).collect();
    let mut c = conversas::Conversas::de_teste_com_sessao(62, 620, sessao, linhas);
    let mut caixa = compositor::Compositor::default();
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let area = ui.max_rect().shrink(20.0);
        let saida = c.mostrar(ui, area, &tarefas, &no_escopo, None, true, caixa.altura(), 0.0, true);
        if let Some(cx) = saida.caixa
            && let Some(t) = tarefas.iter().find(|t| t.id == cx.tarefa)
        {
            caixa.mostrar(ui, cx.rect, &t.agentes, cx.foco, cx.tarefa, true, Some(crate::voz::Estado::Parado));
        }
    });
    foto(&mut h, "conversas-da-sessao");
    // O grupo de ferramentas aberto: cada uma com o argumento inteiro.
    h.get_by_label("ferramentas 1").click();
    h.run_steps(3);
    foto(&mut h, "conversas-ferramentas-abertas");
}

/// Um texto longo colado na caixa: ela cresce até 5 linhas (contando as
/// quebradas pela largura) e depois rola por dentro, sem vazar.
#[test]
fn conversas_texto_longo_na_caixa() {
    let tarefas = tarefas_ficticias();
    let no_escopo: HashSet<i64> = [1, 2].into_iter().collect();
    let mut c = conversas::Conversas::de_teste(62, 620, linhas_ficticias(), true);
    let mut caixa = compositor::Compositor::default();
    let paragrafo = "O cupom de R$ 50 numa compra de R$ 30 deixa o total negativo e o pagamento recusa o pedido; confira o aplicarCupom, os testes do carrinho e a tela do resumo antes de mexer em qualquer outra coisa.";
    caixa.citar(&[paragrafo; 6].join("\n"));
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let area = ui.max_rect().shrink(20.0);
        let saida = c.mostrar(ui, area, &tarefas, &no_escopo, None, true, caixa.altura(), 0.0, true);
        if let Some(cx) = saida.caixa
            && let Some(t) = tarefas.iter().find(|t| t.id == cx.tarefa)
        {
            caixa.mostrar(ui, cx.rect, &t.agentes, cx.foco, cx.tarefa, true, Some(crate::voz::Estado::Parado));
        }
    });
    h.run_steps(3);
    foto(&mut h, "conversas-texto-longo");
}

/// Nenhuma conversa escolhida: a visão do que espera você, em cartões.
#[test]
fn conversas_sem_escolha() {
    let tarefas = tarefas_ficticias();
    let no_escopo: HashSet<i64> = [1, 2].into_iter().collect();
    let rotulos: std::collections::HashMap<i64, String> = [(1, "loja-web".to_string()), (2, "api-pedidos".to_string())].into_iter().collect();
    let mut c = conversas::Conversas::default();
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let area = ui.max_rect().shrink(20.0);
        c.mostrar(ui, area, &tarefas, &no_escopo, Some(&rotulos), true, 78.0, 0.0, true);
    });
    foto(&mut h, "conversas-sem-escolha");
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
    let mudanca =
        |caminho: &str, estado: &str, mais: usize, menos: usize| api::Mudanca { caminho: caminho.into(), estado: estado.into(), mais, menos, binario: false };
    let mudancas = api::Mudancas {
        base: "main".into(),
        arquivos: vec![
            mudanca("src/carrinho/desconto.ts", "M", 4, 1),
            mudanca("src/carrinho/desconto.test.ts", "M", 18, 0),
            mudanca("src/telas/Cupom.tsx", "A", 40, 0),
        ],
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

/// A árvore no estilo novo: ícones pela cor do tipo, pasta aberta e
/// fechada, e a migalha. `entrar`: dois cliques numa pasta (ela vira a raiz).
fn arvore_de_pastas(entrar: bool) -> (arquivos::AbaArquivos, Vec<arquivos::Lugar>) {
    let entrada = |nome: &str, pasta: bool| api::Entrada { nome: nome.into(), pasta, link: false, ignorada: false, bytes: 900, sensivel: false };
    let lista = |e: Vec<api::Entrada>| api::ListaArquivos { entradas: e, mais: false };
    let raiz = lista(vec![
        entrada("docs", true),
        entrada("src", true),
        entrada("tests", true),
        entrada("public", true),
        entrada(".gitignore", false),
        entrada("package.json", false),
        entrada("tsconfig.json", false),
        entrada("README.md", false),
        entrada("vite.config.ts", false),
    ]);
    let mudanca = |caminho: &str, estado: &str| api::Mudanca { caminho: caminho.into(), estado: estado.into(), mais: 3, menos: 1, binario: false };
    let mudancas = api::Mudancas {
        base: "main".into(),
        arquivos: vec![mudanca("docs/fluxo-do-cupom.md", "M"), mudanca("docs/fluxo-pagamento.mmd", "A"), mudanca("src/telas/Cupom.tsx", "A")],
        mais: false,
    };
    let mut aba = arquivos::AbaArquivos::de_teste(api::Origem::Tarefa(62), raiz, mudancas);
    let arvore = aba.arvore_de_teste();
    arvore.pasta_de_teste(
        "docs",
        lista(vec![
            entrada("arquitetura.md", false),
            entrada("fluxo-do-cupom.md", false),
            entrada("fluxo-pagamento.mmd", false),
            entrada("sequencia-login.puml", false),
            entrada("telas.drawio", false),
        ]),
        !entrar,
    );
    arvore.pasta_de_teste("src", lista(vec![entrada("carrinho", true), entrada("telas", true), entrada("main.tsx", false), entrada("api.go", false)]), true);
    arvore.pasta_de_teste(
        "src/telas",
        lista(vec![
            entrada("componentes", true),
            entrada("Cupom.tsx", false),
            entrada("Carrinho.tsx", false),
            entrada("estilo.css", false),
            entrada("logo.svg", false),
        ]),
        entrar,
    );
    arvore.pasta_de_teste("src/telas/componentes", lista(vec![entrada("Botao.tsx", false), entrada("Campo.tsx", false)]), false);
    let ctx = egui::Context::default();
    if entrar {
        arvore.ir_para(&ctx, "src/telas");
        arvore.escolher_de_teste("src/telas/Cupom.tsx");
    } else {
        arvore.escolher_de_teste("docs/fluxo-do-cupom.md");
    }
    let lugares = vec![
        arquivos::Lugar { origem: api::Origem::Tarefa(62), nome: "Esta tarefa (a cópia dela)".into(), pasta: "/home/voce/projetos/loja-web".into() },
        arquivos::Lugar { origem: api::Origem::Projeto(1), nome: "loja-web inteiro".into(), pasta: "/home/voce/projetos/loja-web".into() },
    ];
    (aba, lugares)
}

#[test]
fn tarefa_arquivos_arvore() {
    let (mut aba, lugares) = arvore_de_pastas(false);
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        aba.mostrar(ui, ui.max_rect().shrink(20.0), &lugares, None);
    });
    foto(&mut h, "tarefa-arquivos-arvore");
}

const DOC_DE_EXEMPLO: &str = "# Fluxo do cupom de desconto

O cupom entra no carrinho, a loja confere se ele vale e o total já sai com o desconto. Quem decide é o `servico-de-cupom`; a tela só mostra o que ele responde.

> O desconto nunca passa do valor dos produtos: o frete fica de fora.

## Como o pedido anda

```mermaid
flowchart LR
  A[Cliente digita] --> B[Carrinho pede]
  B --> C{Vale?}
  C -- sim --> D[Total com desconto]
  C -- não --> E[Mostra o motivo]
  subgraph Loja
    B
    C
  end
```

## Regras

- Um cupom por pedido; trocar tira o anterior sem aviso.
- Cupons vencidos aparecem com o motivo, não somem.
- [x] Percentual e valor fixo
- [ ] Cupom só para a primeira compra

| Cupom | Desconto | Vence |
|---|:---:|---:|
| BEMVINDO | 10% | 31/12 |
| FRETE | R$ 15 | 15/01 |

---

## Dúvidas

1. O cupom vale para a loja física?
2. Quem cadastra os cupons novos?
";

#[test]
fn tarefa_arquivos_leitura() {
    let (mut aba, lugares) = arvore_de_pastas(false);
    aba.arvore_de_teste().previa_de_teste("docs/fluxo-do-cupom.md", DOC_DE_EXEMPLO);
    let mut diagrama = true;
    let mut h = harness(1600.0, 900.0, move |ui| {
        // O diagrama já desenhado pelo núcleo (o PNG de verdade, guardado nos testes).
        if std::mem::take(&mut diagrama) {
            let texto = DOC_DE_EXEMPLO.split("```mermaid\n").nth(1).and_then(|r| r.split("\n```").next()).unwrap();
            aba.arvore_de_teste().diagrama_de_teste(ui.ctx(), "mermaid", texto, include_bytes!("../tests/dados/diagrama-fluxo.png"));
        }
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        aba.mostrar(ui, ui.max_rect().shrink(20.0), &lugares, Some("IntelliJ"));
    });
    foto(&mut h, "tarefa-arquivos-leitura");
}

/// Na daily, as páginas levadas viram seções com título e setinha: a
/// arquitetura aberta, as outras fechadas.
#[test]
fn daily_slide_com_paginas() {
    let mut deck = deck_daily();
    let pagina = |id: i64, pagina: i64, titulo: &str, fechada: bool| -> api::AnexoSlide {
        serde_json::from_value(serde_json::json!({"id": id, "tipo": "imagem", "bytes": 1, "largura": 2000, "altura": 1100, "pagina": pagina, "titulo": titulo, "fechada": fechada})).unwrap()
    };
    deck.slides[0].anexos =
        vec![pagina(901, 3, "Arquitetura da loja-web", false), pagina(902, 2, "Tabelas do carrinho", true), pagina(903, 1, "Fluxo do cupom de desconto", true)];
    let tarefa = deck.slides[0].tarefa_id;
    let mut apresentacao: Option<crate::apresentacao::Apresentacao> = None;
    let mut favo = tema::Favo::default();
    let modelo = crate::dados::Modelo::default();
    let mut h = harness(1600.0, 900.0, move |ui| {
        let a = apresentacao.get_or_insert_with(|| {
            let mut a = crate::apresentacao::Apresentacao::nova(
                ui.ctx(),
                1,
                api::Recorte::Perfil,
                None,
                Some(deck.clone()),
                crate::apresentacao::Inicio::Tarefa(tarefa),
                true,
                // Já "em Leitura": a apresentação não troca o tema global (que
                // as outras fotos, em paralelo, usam); a foto sai no escuro.
                tema::Escolha::Leitura,
                false,
            );
            let img = registro::decodificar(include_bytes!("../tests/dados/pagina-arquitetura.png"), None).unwrap();
            a.pagina_de_teste(ui.ctx(), 901, img);
            a
        });
        a.mostrar(ui, &mut favo, &modelo, 0.0);
    });
    foto(&mut h, "daily-slide-com-paginas");
}

/// As páginas que os agentes publicam: a lista, o Archify no pé e a
/// página desenhada no meio (o PNG de verdade, do Chrome).
#[test]
fn tarefa_arquivos_paginas() {
    let (mut aba, lugares) = arvore_de_pastas(false);
    let mut primeira = true;
    let mut h = harness(1600.0, 900.0, move |ui| {
        if std::mem::take(&mut primeira) {
            let lista = vec![
                api::Pagina { id: 3, titulo: "Arquitetura da loja-web".into(), bytes: 18_400, criado_em: "2026-12-09T13:10:00Z".into(), anexo_id: 0 },
                api::Pagina { id: 2, titulo: "Fluxo do cupom, passo a passo".into(), bytes: 9_800, criado_em: "2026-12-08T17:42:00Z".into(), anexo_id: 41 },
                api::Pagina {
                    id: 1,
                    titulo: "Comparação: Redis ou cache em memória".into(),
                    bytes: 12_100,
                    criado_em: "2026-12-05T11:03:00Z".into(),
                    anexo_id: 0,
                },
            ];
            let paginas = crate::paginas::Paginas::de_teste(ui.ctx(), 7, lista, include_bytes!("../tests/dados/pagina-arquitetura.png"));
            aba.com_paginas_de_teste(paginas);
        }
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        aba.mostrar(ui, ui.max_rect().shrink(20.0), &lugares, Some("IntelliJ"));
    });
    foto(&mut h, "tarefa-arquivos-paginas");
}

#[test]
fn tarefa_arquivos_dentro_da_pasta() {
    let (mut aba, lugares) = arvore_de_pastas(true);
    let mut h = harness(1600.0, 900.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        aba.mostrar(ui, ui.max_rect().shrink(20.0), &lugares, None);
    });
    foto(&mut h, "tarefa-arquivos-dentro-da-pasta");
}

/// A Visão geral do workspace: os números, o que espera você, o que roda, o quadro resumido.
#[test]
fn visao_geral() {
    let tarefas = tarefas_ficticias();
    let mut h = harness(1200.0, 800.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect().shrink(20.0)));
        let vista = crate::visao::Vista {
            tarefas: tarefas.iter().filter(|t| !t.conversa).collect(),
            onde: "Clientes",
            hoje: "2026-12-03",
            rodando: true,
            pode_criar: true,
        };
        crate::visao::mostrar(&mut filho, &vista);
    });
    foto(&mut h, "visao-geral");
}

/// Apagar workspace: o que sai e o que fica, e o botão vermelho só com o
/// nome digitado.
#[test]
fn apagar_workspace_confirmacao() {
    let mut dialogo = crate::dialogos::Dialogo::ApagarWorkspace { id: 3, nome: "Clientes".into(), projetos: 5, digitado: String::new(), erro: None };
    let mut h = harness(760.0, 460.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let _ = dialogo.mostrar(ui.ctx(), 1);
    });
    h.run();
    foto(&mut h, "apagar-workspace");
}

#[test]
fn apagar_workspace_com_o_nome() {
    let mut dialogo = crate::dialogos::Dialogo::ApagarWorkspace { id: 3, nome: "Clientes".into(), projetos: 5, digitado: "Clientes".into(), erro: None };
    let mut h = harness(760.0, 460.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let _ = dialogo.mostrar(ui.ctx(), 1);
    });
    h.run();
    foto(&mut h, "apagar-workspace-confere");
}

/// Levar a Colmeia: a árvore com uma lista aberta, o que vai junto e a senha.
#[test]
fn levar_a_colmeia() {
    let t = |id, titulo: &str, coluna: &str| crate::api::TarefaParaLevar {
        id,
        titulo: titulo.into(),
        projeto: "loja-web".into(),
        coluna: coluna.into(),
        atualizada_em: "2026-12-10T10:00:00Z".into(),
    };
    let conteudo = crate::api::ConteudoParaLevar {
        perfis: vec![crate::api::PerfilParaLevar {
            id: 1,
            nome: "Estudo".into(),
            workspaces: vec![
                crate::api::WorkspaceParaLevar {
                    id: 1,
                    nome: "Loja".into(),
                    projetos: 2,
                    tarefas: vec![t(1, "Cupom duplicado", "revisao"), t(2, "Frete grátis", "backlog"), t(3, "Checkout novo", "concluido")],
                },
                crate::api::WorkspaceParaLevar { id: 2, nome: "Estudos".into(), projetos: 1, tarefas: vec![t(4, "Trilha de Go", "trabalhando")] },
            ],
            bancos: 3,
            conhecimento: 5,
            rotinas: 1,
            comandos: 4,
            contas_ia: 1,
        }],
        pasta: "/home/voce".into(),
        chaveiro: true,
    };
    let mut dialogo = crate::dialogos::Dialogo::Levar(Box::new(crate::levar::Levar::de_teste(conteudo)));
    let mut h = harness(900.0, 1000.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let _ = dialogo.mostrar(ui.ctx(), 1);
    });
    h.run();
    foto(&mut h, "levar-a-colmeia");
}

/// Trazer de outra Colmeia: o que vem e a pasta de cada projeto.
#[test]
fn trazer_de_outra_colmeia() {
    let leitura = crate::api::LeituraPacote {
        pede_senha: false,
        nova: true,
        manifesto: Some(crate::api::Manifesto {
            versao: "0.5.0".into(),
            criado_em: "2026-12-15T16:00:00-03:00".into(),
            perfis: vec!["Estudo".into()],
            projetos: vec![
                crate::api::ProjetoNoPacote { id: 1, nome: "loja-web".into(), caminho: "/home/voce/projetos/loja-web".into(), workspace: "Loja".into() },
                crate::api::ProjetoNoPacote { id: 2, nome: "cupom".into(), caminho: "/home/voce/projetos/cupom".into(), workspace: "Loja".into() },
            ],
            tarefas: 32,
            anexos: 124,
            paginas: 24,
            conversas: 12,
            senhas: 3,
            contas: 0,
            bytes: 0,
        }),
    };
    let mut dialogo = crate::dialogos::Dialogo::Trazer(Box::new(crate::levar::Trazer::de_teste(leitura)));
    let mut h = harness(900.0, 760.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let _ = dialogo.mostrar(ui.ctx(), 1);
    });
    h.run();
    foto(&mut h, "trazer-de-outra-colmeia");
}

/// "Ver o que mudou" no menu do perfil: as notas da versão instalada.
#[test]
fn novidades_da_versao() {
    let notas = "### Adicionado\n\n- **Páginas publicadas pelos agentes:** o agente publica uma página na tarefa e ela aparece em Arquivos.\n- **Alt+setas entre os terminais:** Alt+↓ passa para o próximo terminal da tarefa.\n\n### Corrigido\n\n- **Cupom duplicado na loja-web:** o desconto não soma mais duas vezes.";
    let mut dialogo = crate::dialogos::Dialogo::Novidades(crate::dialogos::Novidades::de_teste("0.5.0", notas));
    let mut h = harness(760.0, 560.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().fundo);
        let _ = dialogo.mostrar(ui.ctx(), 1);
    });
    h.run();
    foto(&mut h, "novidades-da-versao");
}

/// O resumo da abelha: a tarefa em destaque, sem o nome do agente.
#[test]
fn resumo_da_abelha() {
    let tarefas = tarefas_ficticias();
    let mut h = harness(420.0, 300.0, move |ui| {
        crate::abelha::resumo(ui.ctx(), "Colmeia", egui::pos2(20.0, 280.0), &tarefas, |_| true, &[], true, 0.0, None);
    });
    foto(&mut h, "resumo-da-abelha");
}

const PLANO_FICTICIO: &str = "# Limitar o cupom ao subtotal\n\nHoje um cupom de R$ 50 numa compra de R$ 30 deixa o total negativo, e o pagamento recusa o pedido.\n\n## O que muda\n\n- `aplicarCupom` limita o desconto ao subtotal do carrinho.\n- A tela do resumo avisa quando sobra valor no cupom, para o cliente saber que ele **não** guarda o resto.\n- O teste `desconto.test.ts` cobre os dois casos.\n\n## Ordem do trabalho\n\n1. Escrever o teste que mostra o total negativo.\n2. Limitar o desconto e rodar os testes do carrinho.\n3. Pôr o aviso na tela e conferir no navegador.\n\n## Falta decidir\n\n- [ ] O cupom com sobra pode ser usado de novo?\n- [x] O frete fica fora do desconto.\n\n> O relatório de vendas lê o total já com o desconto, então não muda.\n\n```\nnpm test -- desconto\n```";

/// O cartão do terminal com um plano: o seletor em cima e, embaixo, o que o
/// modo pede. O terminal de verdade precisa do núcleo: aqui é um texto.
fn foto_do_plano(largura: f32, modo: Modo, nome: &str) {
    let mut planos = Planos::de_teste(620, modo, PLANO_FICTICIO);
    let mut h = harness(largura, 900.0, move |ui| {
        let p = tema::cores();
        ui.painter().rect_filled(ui.max_rect(), 0.0, p.fundo);
        let area = ui.max_rect().shrink(20.0);
        let mut topo = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::right_to_left(egui::Align::Min)));
        if let Some(m) = plano::escolher_modo(&mut topo, planos.modo) {
            planos.modo = m;
        }
        let cartao = egui::Rect::from_min_max(area.min + egui::vec2(0.0, 48.0), area.max);
        ui.painter().rect_filled(cartao, 14.0, p.terminal_fundo);
        let (terminal, documento) = planos.dividir(620, cartao.shrink(8.0));
        if let Some(r) = terminal {
            let texto = "● O plano está ao lado.\n\n✻ Levou 1m 1s · terminou às 9:11".to_string();
            ui.painter().text(r.min + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, texto, egui::FontId::monospace(13.0), p.texto);
        }
        if let Some(r) = documento {
            planos.mostrar(ui, r, 620);
        }
    });
    foto(&mut h, nome);
}

#[test]
fn plano_sozinho() {
    foto_do_plano(1600.0, Modo::Plano, "plano-sozinho");
}

#[test]
fn plano_dividido() {
    foto_do_plano(1600.0, Modo::Dividida, "plano-dividido");
}

/// Meia tela: a coluna estreita, sem o índice.
#[test]
fn plano_dividido_estreito() {
    foto_do_plano(900.0, Modo::Dividida, "plano-dividido-estreito");
}

/// A tela principal de verdade, sem núcleo, na tarefa 61. A 63 ganha um
/// segundo agente, para as fichas aparecerem em tela cheia.
fn colmeia_na_tarefa() -> Harness<'static, crate::Colmeia> {
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 760.0)).with_theme(egui::Theme::Dark).build_eframe(|cc| {
        let mut app = crate::Colmeia::new(cc, None, Default::default());
        app.modelo.projetos = crate::dados::projetos_demo();
        app.modelo.tarefas = tarefas_ficticias();
        let t = &mut app.modelo.tarefas[2];
        let mut revisor = t.agentes[0].clone();
        (revisor.id, revisor.papel) = (631, "revisor".into());
        t.agentes.push(revisor);
        app.editor = None;
        tema::Escolha::Escuro.aplicar(&cc.egui_ctx);
        app.tela = crate::Tela::Quadro;
        app.abrir_tarefa(61, None);
        app
    });
    passos(&mut h);
    h
}

fn passos(h: &mut Harness<'_, crate::Colmeia>) {
    for _ in 0..4 {
        h.step();
    }
}

fn na_tarefa(h: &Harness<'_, crate::Colmeia>) -> i64 {
    match h.state().tela {
        crate::Tela::Tarefa { id, .. } => id,
        _ => 0,
    }
}

fn foto_da_colmeia(h: &mut Harness<'_, crate::Colmeia>, nome: &str) {
    let tolerados = if cfg!(windows) { 100 } else { 0 };
    h.snapshot_options(nome, &SnapshotOptions::default().output_path("tests/fotos").max_failed_pixels(tolerados));
}

/// O botão põe o terminal em tela cheia; as setas passam entre as tarefas
/// sem sair dela, e o botão de sair volta para a tarefa com as abas.
#[test]
fn terminal_em_tela_cheia() {
    let mut h = colmeia_na_tarefa();
    h.get_by_label("Tela cheia").click();
    passos(&mut h);
    assert!(h.state().terminal_cheio.ligado);
    foto_da_colmeia(&mut h, "terminal-tela-cheia");

    h.get_by_label("próxima tarefa").click();
    passos(&mut h);
    assert_eq!(na_tarefa(&h), 62);
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowRight);
    passos(&mut h);
    assert_eq!(na_tarefa(&h), 63);
    assert!(h.state().terminal_cheio.ligado);
    foto_da_colmeia(&mut h, "terminal-tela-cheia-dois-agentes");
    h.get_by_label("tarefa anterior").click();
    passos(&mut h);
    assert_eq!(na_tarefa(&h), 62);

    h.get_by_label("Sair da tela cheia").click();
    passos(&mut h);
    assert!(!h.state().terminal_cheio.ligado);
    assert_eq!(na_tarefa(&h), 62);
}

/// F11 entra e sai, Ctrl+Esc só sai da tela cheia (a tarefa fica), e ir
/// para outra aba também sai.
#[test]
fn terminal_em_tela_cheia_pelas_teclas() {
    let mut h = colmeia_na_tarefa();
    for sair in [(egui::Modifiers::NONE, egui::Key::F11), (egui::Modifiers::CTRL, egui::Key::Escape), (egui::Modifiers::CTRL, egui::Key::Num5)] {
        h.state_mut().aba = crate::tarefa::Aba::Terminal;
        h.key_press(egui::Key::F11);
        passos(&mut h);
        assert!(h.state().terminal_cheio.ligado);
        h.key_press_modifiers(sair.0, sair.1);
        passos(&mut h);
        assert!(!h.state().terminal_cheio.ligado, "{sair:?}");
        assert_eq!(na_tarefa(&h), 61);
    }
    // Fora da aba Terminal, F11 não faz nada.
    h.key_press(egui::Key::F11);
    passos(&mut h);
    assert!(!h.state().terminal_cheio.ligado);
}

/// O plano na tela de verdade: Ctrl+Shift+R passa entre os modos, na tarefa
/// e em tela cheia (com um agente só, o seletor vai para a faixa de cima).
#[test]
fn plano_na_tarefa_e_em_tela_cheia() {
    let mut h = colmeia_na_tarefa();
    h.state_mut().planos = Planos::de_teste(610, Modo::Terminal, PLANO_FICTICIO);
    let trocar = |h: &mut Harness<'_, crate::Colmeia>| {
        h.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::R);
        // A pílula do seletor desliza até o lugar.
        passos(h);
        h.run_steps(12);
    };
    trocar(&mut h);
    assert!(h.state().planos.so_o_plano(610));
    trocar(&mut h);
    assert_eq!(h.state().planos.modo, Modo::Dividida);
    foto_da_colmeia(&mut h, "tarefa-com-plano");
    h.key_press(egui::Key::F11);
    passos(&mut h);
    assert!(h.state().terminal_cheio.ligado);
    trocar(&mut h);
    trocar(&mut h);
    assert!(h.state().planos.so_o_plano(610));
    foto_da_colmeia(&mut h, "terminal-tela-cheia-plano");
}

/// O painel dos subagentes: abre pelo botão, troca de conversa no clique e
/// sai ao escolher um modo do plano; em tela cheia, o botão vai para a faixa.
#[test]
fn subagentes_na_tarefa() {
    use crate::api::{MensagemSessao, Subagente};
    let m = |tipo: &str, texto: &str, nome: &str, argumento: &str| MensagemSessao {
        tipo: tipo.into(),
        texto: texto.into(),
        nome: nome.into(),
        argumento: argumento.into(),
        hora: "09:11".into(),
    };
    let agora = crate::subagentes::agora();
    let sub = |id: &str, descricao: &str, tipo: &str, estado: &str, ha: i64, quieto: i64, passo| Subagente {
        id: id.into(),
        tipo: tipo.into(),
        descricao: descricao.into(),
        estado: estado.into(),
        // Meio minuto de folga: o teste não troca de minuto no meio.
        inicio: agora - ha - 30,
        ultima: agora - quieto - 30,
        passo: Some(passo),
        ferramentas: 12,
    };
    let lista = vec![
        sub(
            "a1",
            "Testando carrossel de depoimentos",
            "general-purpose",
            "rodando",
            14 * 3600 + 47 * 60,
            14 * 3600,
            m("ferramenta", "", "Bash", "npm run test:carrossel -- --watch"),
        ),
        sub("a2", "Conferindo o contraste dos botões", "general-purpose", "rodando", 180, 0, m("agente", "Falta o botão de comprar no tema claro.", "", "")),
        sub("a3", "Achar onde o cupom é aplicado", "Explore", "terminou", 5000, 4700, m("agente", "O desconto é aplicado em desconto.ts.", "", "")),
    ];
    let conversa = [
        m("voce", "Teste o carrossel de depoimentos da página inicial no celular e no computador.", "", ""),
        m("agente", "Vou abrir a página e ver como o carrossel se comporta nas duas larguras.", "", ""),
        m("ferramenta", "", "Read", "/loja-web/src/Carrossel.tsx"),
        m("ferramenta", "", "Bash", "npm run dev"),
        m(
            "agente",
            "No celular ele passa sozinho e para no toque. No computador, a seta da direita **não** chega ao último depoimento. Vou rodar os testes dele.",
            "",
            "",
        ),
        m("ferramenta", "", "Bash", "npm run test:carrossel -- --watch"),
    ];
    let mut h = colmeia_na_tarefa();
    h.state_mut().planos = Planos::de_teste(610, Modo::Dividida, PLANO_FICTICIO);
    h.state_mut().subagentes = crate::subagentes::Subagentes::de_teste(610, false, lista, &conversa);
    passos(&mut h);
    h.get_by_label("Subagentes").click();
    passos(&mut h);
    h.run_steps(12);
    assert!(h.state().subagentes.a_vista(610));
    assert_eq!(h.state().planos.modo, Modo::Terminal);
    foto_da_colmeia(&mut h, "tarefa-com-subagentes");

    h.get_by_label("subagente Achar onde o cupom é aplicado").click();
    passos(&mut h);
    h.get_by_label("subagente Testando carrossel de depoimentos").click();
    h.key_press(egui::Key::F11);
    passos(&mut h);
    h.run_steps(12);
    assert!(h.state().terminal_cheio.ligado);
    foto_da_colmeia(&mut h, "terminal-tela-cheia-subagentes");

    h.get_by_label("fechar subagentes").click();
    passos(&mut h);
    assert!(!h.state().subagentes.a_vista(610));
    h.get_by_label("Subagentes").click();
    passos(&mut h);
    h.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::R);
    passos(&mut h);
    assert!(!h.state().subagentes.a_vista(610));
    assert!(h.state().planos.so_o_plano(610));
}

/// Os trechos da resposta com a moldura e o botão. Clicar copia o original:
/// o comando que o terminal partiu em duas linhas vai numa só.
#[test]
fn copiar_do_terminal() {
    use crate::copiar::testes::{NO_TERMINAL, da_resposta};
    let mut terminal = None;
    let trechos = std::sync::Arc::new(da_resposta());
    let mut h = harness(900.0, 960.0, move |ui| {
        ui.painter().rect_filled(ui.max_rect(), 0.0, tema::cores().terminal_fundo);
        let t = terminal.get_or_insert_with(|| crate::terminal::TerminalAgente::de_teste(ui.ctx(), NO_TERMINAL));
        t.destacar(trechos.clone());
        t.mostrar(ui, 13.0, true);
    });
    h.run();
    foto(&mut h, "copiar-do-terminal");
    h.get_all_by_label("Copiar o código").next().expect("o primeiro código").click();
    h.step();
    let copiado = h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(t) => Some(t.clone()),
        _ => None,
    });
    let copiado = copiado.expect("copiou");
    assert_eq!(copiado.lines().count(), 2);
    assert!(copiado.lines().nth(1).is_some_and(|l| l.starts_with("npm test") && l.ends_with("--maxWorkers=2")));
}
