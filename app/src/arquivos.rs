//! A aba Arquivos, só leitura, da pasta de uma tarefa ou de um projeto
//! inteiro (o chip "Onde" troca entre a cópia da tarefa, o projeto e os
//! outros projetos do workspace). À esquerda, uma busca só: pelo nome
//! (Ctrl+P, enquanto digita) ou no código (Ctrl+Shift+F, com Enter), sobre a
//! árvore da pasta ou a lista do que mudou; no meio, o arquivo aberto ou o
//! diff dele contra a branch base. Para editar, o botão abre no editor
//! (IntelliJ), na linha.
//!
//! Sem arquivo aberto, o meio é o começo: as três buscas com as teclas, os
//! arquivos abertos há pouco (ou, antes de abrir algum, os que mudaram
//! nesta branch) e, no pé, as teclas da árvore.
//!
//! A busca, o diff e o que mudou vêm prontos do núcleo, que confina tudo à
//! pasta e corta os resultados. Nada roda por tempo: cada pedido sai de uma
//! ação (digitar, Enter, abrir a aba) numa thread.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, Align2, CornerRadius, FontId, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::api;
use crate::gaveta::{self, PedidoGaveta, cor_da_mudanca};
use crate::paginas::Paginas;
use crate::registro::{self, em_segundo_plano, texto_cortado};
use crate::tema::{self, cores, forte};

const LINHA: f32 = 26.0;
const LINHA_ACHADO: f32 = 22.0;
const LINHA_DIFF: f32 = 18.0;
/// Quantos arquivos abertos há pouco a aba lembra (por tarefa, enquanto a
/// Colmeia está aberta).
const RECENTES: usize = 6;

enum Estado<T> {
    Nada,
    Carregando,
    Pronto(T),
    Erro(String),
}

enum Resposta {
    Nomes(String, Result<api::BuscaNome, String>),
    Texto(String, Result<api::BuscaTexto, String>),
    Mudancas(Result<api::Mudancas, String>),
    Diff(String, Result<api::Diferenca, String>),
    Github(Result<api::Github, String>),
    /// A branch foi enviada ao origin (ou não); com ela vai a situação nova.
    Enviado(Result<api::Github, String>),
}

/// Uma fileira da busca por texto: o arquivo (cabeçalho do grupo) ou uma linha achada.
enum Fileira {
    Arquivo(usize),
    Achado(usize),
}

/// Um lugar de onde ler os arquivos: a origem, o nome que o chip mostra e
/// a pasta no disco (para abrir no sistema).
#[derive(Clone, Debug, PartialEq)]
pub struct Lugar {
    pub origem: api::Origem,
    pub nome: String,
    pub pasta: String,
}

pub struct AbaArquivos {
    origem: api::Origem,
    /// As páginas HTML que os agentes publicaram (só na aba da tarefa).
    paginas: Option<Paginas>,
    ver_paginas: bool,
    arvore: gaveta::Arvore,
    /// A busca é uma só: pelo nome ou, com `modo_codigo`, no código.
    modo_codigo: bool,
    /// O README da raiz já abriu sozinho (uma vez por lugar).
    abriu_leia_me: bool,
    nome: String,
    nomes: Estado<api::BuscaNome>,
    texto: String,
    maiusculas: bool,
    texto_pedido: String,
    achados: Estado<api::BuscaTexto>,
    mudancas: Estado<api::Mudancas>,
    mudadas: HashMap<String, api::Mudanca>,
    /// A coluna da esquerda mostra só o que mudou (em vez da árvore).
    so_mudou: bool,
    /// O meio mostra o diff do arquivo aberto (em vez do arquivo).
    ver_diff: bool,
    diff: Option<(String, Estado<api::Diferenca>)>,
    focar_nome: bool,
    focar_texto: bool,
    /// A branch da tarefa no GitHub: enviada, PR e checks (a faixa do "Mudou").
    github: Estado<api::Github>,
    enviando: bool,
    /// Depois de enviar, a página de abrir o PR, para abrir no navegador.
    abrir_depois: Option<String>,
    erro_envio: Option<String>,
    /// Os arquivos abertos nesta tarefa, do último para o primeiro.
    recentes: Vec<String>,
    /// O que estava aberto no quadro anterior, para notar a troca.
    ultimo_aberto: Option<String>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

impl AbaArquivos {
    pub fn nova(ctx: &egui::Context, origem: api::Origem) -> AbaArquivos {
        let paginas = match origem {
            api::Origem::Tarefa(id) => Some(Paginas::nova(ctx, id)),
            api::Origem::Projeto(_) => None,
        };
        let mut a = AbaArquivos {
            origem,
            paginas,
            ver_paginas: false,
            arvore: gaveta::Arvore::nova(ctx, origem),
            modo_codigo: false,
            abriu_leia_me: false,
            nome: String::new(),
            nomes: Estado::Nada,
            texto: String::new(),
            maiusculas: false,
            texto_pedido: String::new(),
            achados: Estado::Nada,
            mudancas: Estado::Nada,
            mudadas: HashMap::new(),
            so_mudou: false,
            ver_diff: false,
            diff: None,
            focar_nome: false,
            focar_texto: false,
            github: Estado::Nada,
            enviando: false,
            abrir_depois: None,
            erro_envio: None,
            recentes: Vec::new(),
            ultimo_aberto: None,
            canal: mpsc::channel(),
        };
        a.pedir_mudancas(ctx);
        a.pedir_github(ctx);
        a
    }

    /// A aba com a árvore e o que mudou já lidos, para as fotos.
    #[cfg(test)]
    pub fn de_teste(origem: api::Origem, raiz: api::ListaArquivos, mudancas: api::Mudancas) -> AbaArquivos {
        AbaArquivos {
            origem,
            paginas: None,
            ver_paginas: false,
            arvore: gaveta::Arvore::de_teste(origem, raiz),
            modo_codigo: false,
            abriu_leia_me: true,
            nome: String::new(),
            nomes: Estado::Nada,
            texto: String::new(),
            maiusculas: false,
            texto_pedido: String::new(),
            achados: Estado::Nada,
            mudadas: mudancas.arquivos.iter().map(|a| (a.caminho.clone(), a.clone())).collect(),
            mudancas: Estado::Pronto(mudancas),
            so_mudou: false,
            ver_diff: false,
            diff: None,
            focar_nome: false,
            focar_texto: false,
            github: Estado::Nada,
            enviando: false,
            abrir_depois: None,
            erro_envio: None,
            recentes: Vec::new(),
            ultimo_aberto: None,
            canal: mpsc::channel(),
        }
    }

    /// Com as páginas prontas e o segmento Páginas aberto, para as fotos.
    #[cfg(test)]
    pub fn com_paginas_de_teste(&mut self, paginas: Paginas) {
        self.paginas = Some(paginas);
        self.ver_paginas = true;
    }

    /// Um agente publicou ou a tela removeu uma página: a lista vem de novo.
    pub fn paginas_mudaram(&mut self, ctx: &egui::Context) {
        if let Some(p) = &mut self.paginas {
            p.pedir_lista(ctx);
        }
    }

    #[cfg(test)]
    pub fn arvore_de_teste(&mut self) -> &mut gaveta::Arvore {
        &mut self.arvore
    }

    /// Ao voltar para a aba: o agente pode ter mudado arquivos desde a última vez.
    pub fn ao_abrir(&mut self, ctx: &egui::Context) {
        self.pedir_mudancas(ctx);
        self.pedir_github(ctx);
        if self.ver_diff
            && let Some(caminho) = self.arvore.aberto().map(str::to_string)
        {
            self.pedir_diff(ctx, &caminho, false);
        }
    }

    /// Ctrl+P: a busca pelo nome ganha o teclado.
    pub fn focar_nome(&mut self) {
        self.modo_codigo = false;
        self.focar_nome = true;
    }

    /// Ctrl+Shift+F: a busca no código ganha o teclado.
    pub fn focar_texto(&mut self) {
        self.modo_codigo = true;
        self.focar_texto = true;
    }

    pub fn origem(&self) -> api::Origem {
        self.origem
    }

    /// Passa a ler de outro lugar: a árvore, as buscas, o que mudou e o
    /// aberto há pouco recomeçam do zero nele.
    pub fn trocar(&mut self, ctx: &egui::Context, origem: api::Origem) {
        if origem == self.origem {
            return;
        }
        self.origem = origem;
        self.arvore = gaveta::Arvore::nova(ctx, origem);
        self.nome.clear();
        self.texto.clear();
        self.texto_pedido.clear();
        self.nomes = Estado::Nada;
        self.achados = Estado::Nada;
        self.mudancas = Estado::Nada;
        self.mudadas.clear();
        self.so_mudou = false;
        self.ver_diff = false;
        self.diff = None;
        self.github = Estado::Nada;
        self.enviando = false;
        self.abrir_depois = None;
        self.erro_envio = None;
        self.recentes.clear();
        self.ultimo_aberto = None;
        self.abriu_leia_me = false;
        self.pedir_mudancas(ctx);
        self.pedir_github(ctx);
    }

    /// Quantos arquivos mudaram contra a base (o número da aba), se já se sabe.
    pub fn quantas_mudaram(&self) -> Option<usize> {
        match &self.mudancas {
            Estado::Pronto(m) => Some(m.arquivos.len()),
            _ => None,
        }
    }

    fn pedir_mudancas(&mut self, ctx: &egui::Context) {
        if !matches!(self.mudancas, Estado::Pronto(_)) {
            self.mudancas = Estado::Carregando;
        }
        let origem = self.origem;
        em_segundo_plano(&self.canal.0, ctx, move || Resposta::Mudancas(api::mudancas(origem)));
    }

    /// O GitHub é da branch da tarefa: num projeto inteiro não há o que pedir.
    fn pedir_github(&mut self, ctx: &egui::Context) {
        let api::Origem::Tarefa(tarefa) = self.origem else { return };
        if !matches!(self.github, Estado::Pronto(_)) {
            self.github = Estado::Carregando;
        }
        em_segundo_plano(&self.canal.0, ctx, move || Resposta::Github(api::github(tarefa)));
    }

    /// Manda a branch ao origin; `abrir` diz para abrir a página do PR quando chegar.
    fn enviar(&mut self, ctx: &egui::Context, abrir: bool) {
        let api::Origem::Tarefa(tarefa) = self.origem else { return };
        self.enviando = true;
        self.erro_envio = None;
        self.abrir_depois = None;
        let (envio, ctx2) = (self.canal.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = api::enviar_ao_github(tarefa);
            let r = r.map(|mut g| {
                // O que abrir fica na própria resposta, para a faixa decidir.
                if !abrir {
                    g.comparar.clear();
                }
                g
            });
            let _ = envio.send(Resposta::Enviado(r));
            ctx2.request_repaint();
        });
    }

    fn pedir_nomes(&mut self, ctx: &egui::Context) {
        let (origem, termo) = (self.origem, self.nome.trim().to_string());
        if termo.is_empty() {
            self.nomes = Estado::Nada;
            return;
        }
        if !matches!(self.nomes, Estado::Pronto(_)) {
            self.nomes = Estado::Carregando;
        }
        em_segundo_plano(&self.canal.0, ctx, move || {
            let r = api::buscar_nome(origem, &termo);
            Resposta::Nomes(termo, r)
        });
    }

    fn pedir_texto(&mut self, ctx: &egui::Context) {
        let (origem, termo, maiusculas) = (self.origem, self.texto.clone(), self.maiusculas);
        if termo.trim().is_empty() {
            self.achados = Estado::Nada;
            return;
        }
        self.texto_pedido = termo.clone();
        self.achados = Estado::Carregando;
        em_segundo_plano(&self.canal.0, ctx, move || {
            let r = api::buscar_texto(origem, &termo, maiusculas);
            Resposta::Texto(termo, r)
        });
    }

    fn pedir_diff(&mut self, ctx: &egui::Context, caminho: &str, mostrar: bool) {
        self.diff = Some((caminho.to_string(), Estado::Carregando));
        let (origem, caminho) = (self.origem, caminho.to_string());
        em_segundo_plano(&self.canal.0, ctx, move || {
            let r = api::ver_mudanca(origem, &caminho, mostrar);
            Resposta::Diff(caminho, r)
        });
    }

    fn receber(&mut self) {
        while let Ok(r) = self.canal.1.try_recv() {
            match r {
                // Só vale a resposta do termo que está no campo.
                Resposta::Nomes(termo, r) if termo == self.nome.trim() => {
                    self.nomes = match r {
                        Ok(n) => Estado::Pronto(n),
                        Err(e) => Estado::Erro(e),
                    }
                }
                Resposta::Texto(termo, r) if termo == self.texto_pedido => {
                    self.achados = match r {
                        Ok(a) => Estado::Pronto(a),
                        Err(e) => Estado::Erro(e),
                    }
                }
                Resposta::Mudancas(r) => match r {
                    Ok(m) => {
                        self.mudadas = m.arquivos.iter().map(|a| (a.caminho.clone(), a.clone())).collect();
                        self.mudancas = Estado::Pronto(m);
                    }
                    Err(e) => {
                        self.mudadas.clear();
                        self.mudancas = Estado::Erro(e);
                    }
                },
                Resposta::Diff(caminho, r) => {
                    if let Some((c, estado)) = &mut self.diff
                        && *c == caminho
                    {
                        *estado = match r {
                            Ok(d) => Estado::Pronto(d),
                            Err(e) => Estado::Erro(e),
                        };
                    }
                }
                Resposta::Github(r) => {
                    self.github = match r {
                        Ok(g) => Estado::Pronto(g),
                        Err(e) => Estado::Erro(e),
                    }
                }
                Resposta::Enviado(r) => {
                    self.enviando = false;
                    match r {
                        Ok(g) => {
                            if !g.comparar.is_empty() {
                                self.abrir_depois = Some(g.comparar.clone());
                            }
                            self.github = Estado::Pronto(g);
                        }
                        Err(e) => self.erro_envio = Some(e),
                    }
                }
                _ => {}
            }
        }
    }

    /// O arquivo que acabou de abrir (pela árvore, pelas buscas ou pelo
    /// começo) vai para o alto dos abertos há pouco.
    fn lembrar_aberto(&mut self) {
        let aberto = self.arvore.aberto().map(str::to_string);
        if aberto == self.ultimo_aberto {
            return;
        }
        if let Some(c) = &aberto {
            self.recentes.retain(|r| r != c);
            self.recentes.insert(0, c.clone());
            self.recentes.truncate(RECENTES);
        }
        self.ultimo_aberto = aberto;
    }

    /// Abre um arquivo no meio: no diff, se `diff`, ou no texto (na linha).
    fn abrir(&mut self, ctx: &egui::Context, caminho: &str, linha: Option<usize>, diff: bool) {
        self.arvore.abrir_na_linha(ctx, caminho, linha, false);
        self.ver_diff = diff;
        if diff {
            self.pedir_diff(ctx, caminho, false);
        }
    }

    /// Desenha a aba em `area`. `lugares`: de onde dá para ler (o atual é o
    /// da origem desta aba; mais de um, o chip "Onde" troca). `editor`: o
    /// nome do editor, se houver.
    pub fn mostrar(&mut self, ui: &mut egui::Ui, area: Rect, lugares: &[Lugar], editor: Option<&str>) -> Option<PedidoGaveta> {
        self.receber();
        self.abrir_leia_me(ui.ctx());
        self.lembrar_aberto();
        let lado = (area.width() * 0.26).clamp(260.0, 340.0);
        let vao = 12.0;
        let esquerda = Rect::from_min_size(area.min, vec2(lado, area.height()));
        let meio = Rect::from_min_max(pos2(esquerda.right() + vao, area.top()), area.max);
        let mut pedido = None;
        for (coluna, f) in [(esquerda, 0), (meio, 1)] {
            painel(ui, coluna);
            let mut filho = ui.new_child(
                egui::UiBuilder::new().id_salt(("aba-arquivos", self.origem, f)).max_rect(coluna.shrink(12.0)).layout(egui::Layout::top_down(egui::Align::Min)),
            );
            filho.set_clip_rect(coluna.shrink(2.0));
            let pg = if f == 0 { self.coluna_esquerda(&mut filho, lugares) } else { self.coluna_meio(&mut filho, editor) };
            if pg.is_some() {
                pedido = pg;
            }
        }
        pedido
    }

    /// A coluna da esquerda: onde, a busca, e a árvore ou o que mudou (ou
    /// os resultados da busca, no lugar deles).
    fn coluna_esquerda(&mut self, ui: &mut egui::Ui, lugares: &[Lugar]) -> Option<PedidoGaveta> {
        let ctx = ui.ctx().clone();
        let mut pedido = self.linha_do_lugar(ui, lugares);
        ui.add_space(8.0);
        let buscando = self.linha_da_busca(ui);
        ui.add_space(8.0);
        if buscando {
            if self.modo_codigo {
                self.resultados_texto(ui);
            } else {
                self.resultados_nome(ui);
            }
            return pedido;
        }
        // Só com git há o que mudou; sem, a árvore vai direto.
        let n = self.quantas_mudaram().unwrap_or(0);
        let com_git = !matches!(&self.mudancas, Estado::Erro(_)) && (n > 0 || self.so_mudou);
        if !com_git {
            self.so_mudou = false;
        }
        // Pasta, Mudou (com git) e Páginas (na tarefa): o segmento só com mais de um.
        let rotulo_mudou = format!("Mudou {n}");
        let rotulo_paginas = match self.paginas.as_ref().map(Paginas::quantas) {
            Some(0) | None => "Páginas".to_string(),
            Some(k) => format!("Páginas {k}"),
        };
        let mut opcoes: Vec<&str> = vec!["Pasta"];
        if com_git {
            opcoes.push(&rotulo_mudou);
        }
        if self.paginas.is_some() {
            opcoes.push(&rotulo_paginas);
        }
        if opcoes.len() > 1 {
            let atual = if self.ver_paginas { opcoes.len() - 1 } else { usize::from(self.so_mudou) };
            if let Some(i) = tema::segmentado_com_largura(ui, &opcoes, atual, Some(ui.available_width())) {
                self.ver_paginas = self.paginas.is_some() && i == opcoes.len() - 1;
                self.so_mudou = com_git && i == 1;
            }
            ui.add_space(6.0);
        }
        if self.ver_paginas
            && let Some(p) = &mut self.paginas
        {
            return p.lista(ui).or(pedido);
        }
        if self.so_mudou {
            return self.lista_mudancas(ui).or(pedido);
        }
        let pasta = self.lugar_atual(lugares).map(|l| l.pasta.clone()).unwrap_or_default();
        self.migalha(ui, &pasta);
        ui.add_space(4.0);
        let mudadas = std::mem::take(&mut self.mudadas);
        let da_arvore = self.arvore.mostrar_arvore(ui, &pasta, &mudadas);
        self.mudadas = mudadas;
        if da_arvore.is_some() {
            pedido = da_arvore;
        }
        // Abrir um arquivo pela árvore mostra o arquivo (não o diff).
        if self.ver_diff && self.diff.as_ref().map(|(c, _)| c.as_str()) != self.arvore.aberto() {
            self.ver_diff = false;
        }
        let _ = ctx;
        pedido
    }

    /// A migalha da árvore: voltar, subir e o caminho da pasta mostrada
    /// (cada parte leva até ela). Dois cliques numa pasta entram nela.
    fn migalha(&mut self, ui: &mut egui::Ui, pasta: &str) {
        let p = cores();
        let ctx = ui.ctx().clone();
        let raiz = pasta.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or("raiz").to_string();
        let vista = self.arvore.vista().to_string();
        let mut ir: Option<String> = None;
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            if tema::botao_icone_com(ui, tema::Icone::Anterior, 24.0, self.arvore.pode_voltar()).on_hover_text("Voltar  Alt+←").clicked() {
                self.arvore.voltar(&ctx);
            }
            if tema::botao_icone_com(ui, tema::Icone::Subir, 24.0, !vista.is_empty()).on_hover_text("Subir uma pasta  Backspace").clicked() {
                self.arvore.subir(&ctx);
            }
            ui.add_space(4.0);
            let mut partes = vec![(raiz, String::new())];
            let mut acumulado = String::new();
            for parte in vista.split('/').filter(|s| !s.is_empty()) {
                acumulado = if acumulado.is_empty() { parte.to_string() } else { format!("{acumulado}/{parte}") };
                partes.push((parte.to_string(), acumulado.clone()));
            }
            // Caminho comprido: o começo vira "…" e ficam as duas últimas.
            let total = partes.len();
            for (i, (nome, caminho)) in partes.into_iter().enumerate() {
                if total > 3 && i > 0 && i < total - 2 {
                    if i == 1 {
                        ui.label(egui::RichText::new("› …").size(12.5).color(p.suave));
                    }
                    continue;
                }
                if i > 0 {
                    ui.label(egui::RichText::new("›").size(12.5).color(p.suave));
                }
                let atual = i == total - 1;
                let fonte = FontId::proportional(12.5);
                let g = ui.painter().layout_no_wrap(nome.clone(), fonte.clone(), p.texto);
                let largura = (g.size().x + 12.0).min(ui.available_width().max(24.0));
                let (rect, r) = ui.allocate_exact_size(vec2(largura, 22.0), if atual { Sense::hover() } else { Sense::click() });
                if atual {
                    ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
                } else {
                    tema::fundo_ao_passar(ui, &r, rect, tema::RAIO_ETIQUETA, true);
                }
                let cor = if atual || r.hovered() { p.texto } else { p.suave };
                texto_cortado(ui.painter(), pos2(rect.left() + 6.0, rect.center().y), &nome, fonte, cor, rect.width() - 8.0);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    ir = Some(caminho);
                }
            }
        });
        if let Some(c) = ir {
            self.arvore.ir_para(&ctx, &c);
        }
    }

    /// Sem nada aberto, o README da raiz abre sozinho, uma vez: o meio
    /// começa com o que o projeto diz de si, não vazio.
    fn abrir_leia_me(&mut self, ctx: &egui::Context) {
        if self.abriu_leia_me || self.arvore.aberto().is_some() {
            return;
        }
        let Some(raiz) = self.arvore.raiz() else { return };
        self.abriu_leia_me = true;
        let leia_me = raiz
            .entradas
            .iter()
            .find(|e| !e.pasta && !e.link && e.nome.to_lowercase().starts_with("readme") && e.nome.to_lowercase().ends_with(".md"))
            .map(|e| e.nome.clone());
        if let Some(nome) = leia_me {
            self.abrir(ctx, &nome, None, false);
            // Aberto por conta própria, não entra nos "abertos há pouco".
            self.ultimo_aberto = Some(nome);
        }
    }

    fn lugar_atual<'a>(&self, lugares: &'a [Lugar]) -> Option<&'a Lugar> {
        lugares.iter().find(|l| l.origem == self.origem).or(lugares.first())
    }

    /// Onde: o chip com o lugar (ou só o nome, com um lugar) e, à direita,
    /// atualizar e abrir a pasta no sistema.
    fn linha_do_lugar(&mut self, ui: &mut egui::Ui, lugares: &[Lugar]) -> Option<PedidoGaveta> {
        let p = cores();
        let ctx = ui.ctx().clone();
        let atual = self.lugar_atual(lugares).cloned();
        let mut pedido = None;
        let mut trocar = None;
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let dica = atual.as_ref().map(|l| format!("Abrir a pasta no sistema\n{}", l.pasta)).unwrap_or_else(|| "Abrir a pasta no sistema".into());
                if tema::botao_icone(ui, tema::Icone::Pasta, 28.0).on_hover_text(dica).clicked()
                    && let Some(l) = &atual
                {
                    pedido = Some(PedidoGaveta::AbrirPasta(l.pasta.clone()));
                }
                if tema::botao_icone(ui, tema::Icone::Ciclo, 28.0).on_hover_text("Ler a pasta de novo").clicked() {
                    self.arvore.atualizar(&ctx);
                    self.pedir_mudancas(&ctx);
                }
                let largura = ui.available_width() - 4.0;
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let nome = atual.as_ref().map(|l| l.nome.as_str()).unwrap_or("Arquivos");
                    if lugares.len() > 1 {
                        // O nome do lugar como cabeçalho do explorador, com a
                        // seta: clicar troca de lugar.
                        let (rect, r) = ui.allocate_exact_size(vec2(largura, 28.0), Sense::click());
                        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(atual.as_ref().map(|l| l.pasta.clone()).unwrap_or_default());
                        tema::fundo_ao_passar(ui, &r, rect, tema::RAIO_ETIQUETA, true);
                        let g = tema::cortar(ui.painter(), nome, egui::TextFormat::simple(forte(14.0), p.texto), rect.width() - 30.0, 1, true);
                        ui.painter().galley(pos2(rect.left() + 6.0, rect.center().y - g.size().y / 2.0), g.clone(), p.texto);
                        let c = pos2(rect.left() + 6.0 + g.size().x + 12.0, rect.center().y + 0.5);
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![c + vec2(-3.5, -1.5), c + vec2(3.5, -1.5), c + vec2(0.0, 2.5)],
                            p.suave,
                            Stroke::NONE,
                        ));
                        egui::Popup::menu(&r).show(|ui| {
                            ui.set_min_width(260.0);
                            for l in lugares {
                                if tema::opcao_menu_com(ui, &l.nome, Some(&l.pasta), true) {
                                    trocar = Some(l.origem);
                                    ui.close();
                                }
                            }
                        });
                    } else {
                        let (rect, _) = ui.allocate_exact_size(vec2(largura, 28.0), Sense::hover());
                        texto_cortado(ui.painter(), pos2(rect.left() + 6.0, rect.center().y), nome, forte(14.0), p.texto, rect.width() - 6.0);
                    }
                });
            });
        });
        if let Some(origem) = trocar {
            self.trocar(&ctx, origem);
        }
        pedido
    }

    /// A busca: um campo (pelo nome, ou no código com o chip "Código" e o
    /// "Aa" das maiúsculas). Devolve se há uma busca na tela, no lugar da árvore.
    fn linha_da_busca(&mut self, ui: &mut egui::Ui) -> bool {
        let p = cores();
        let ctx = ui.ctx().clone();
        let mut buscar = false;
        let mut limpar = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // Os chips à direita, o campo com o resto.
            let chips = if self.modo_codigo { 2 } else { 1 };
            let largura = ui.available_width() - chips as f32 * 40.0 - 20.0;
            let (id, dica) = if self.modo_codigo {
                (Id::new(("busca-texto", self.origem)), "Buscar no código  Ctrl+Shift+F")
            } else {
                (Id::new(("busca-nome", self.origem)), "Buscar arquivo  Ctrl+P")
            };
            let texto = if self.modo_codigo { &mut self.texto } else { &mut self.nome };
            let campo = ui.add(egui::TextEdit::singleline(texto).id(id).hint_text(dica).desired_width(largura).margin(egui::Margin::symmetric(8, 6)));
            if std::mem::take(&mut self.focar_nome) || std::mem::take(&mut self.focar_texto) {
                campo.request_focus();
            }
            let com_foco = campo.has_focus();
            if com_foco && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                limpar = true;
            }
            let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if self.modo_codigo {
                buscar = enter;
                let aa = tema::chip_alternar(ui, "Aa", self.maiusculas).on_hover_text("Diferenciar maiúsculas");
                if aa.clicked() {
                    self.maiusculas = !self.maiusculas;
                    buscar = !self.texto.trim().is_empty();
                }
            } else {
                if campo.changed() {
                    self.pedir_nomes(&ctx);
                }
                // Enter abre o primeiro achado.
                if enter
                    && let Estado::Pronto(n) = &self.nomes
                    && let Some(primeiro) = n.arquivos.first().map(|a| a.caminho.clone())
                {
                    self.abrir(&ctx, &primeiro, None, false);
                }
            }
            let codigo = tema::chip_alternar(ui, "</>", self.modo_codigo).on_hover_text(if self.modo_codigo {
                "Voltar à busca pelo nome (Ctrl+P)"
            } else {
                "Buscar no código (Ctrl+Shift+F)"
            });
            if codigo.clicked() {
                self.modo_codigo = !self.modo_codigo;
                if self.modo_codigo {
                    self.focar_texto = true;
                } else {
                    self.focar_nome = true;
                }
            }
        });
        if limpar {
            if self.modo_codigo {
                self.texto.clear();
                self.texto_pedido.clear();
                self.achados = Estado::Nada;
            } else {
                self.nome.clear();
                self.nomes = Estado::Nada;
            }
        }
        if buscar {
            self.pedir_texto(&ctx);
        }
        if self.modo_codigo {
            if self.texto.trim().is_empty() {
                return false;
            }
            if matches!(self.achados, Estado::Nada) {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Enter busca. Olha os arquivos de texto da pasta, sem os ignorados pelo git nem os que costumam ter senha.")
                        .size(11.5)
                        .color(p.suave),
                );
            }
            return true;
        }
        !self.nome.trim().is_empty()
    }

    fn resultados_nome(&mut self, ui: &mut egui::Ui) {
        let p = cores();
        let ctx = ui.ctx().clone();
        let nomes = match &self.nomes {
            Estado::Pronto(n) => n,
            Estado::Erro(e) => {
                aviso(ui, e, true);
                return;
            }
            _ => {
                tema::esqueleto(ui.painter(), Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 14.0)), tema::RAIO_ETIQUETA);
                return;
            }
        };
        if nomes.arquivos.is_empty() {
            aviso(ui, "Nenhum arquivo com esse nome.", false);
            return;
        }
        let mut abrir = None;
        tema::linhas_coladas(
            ui,
            egui::ScrollArea::vertical().id_salt(("nomes", self.origem)).auto_shrink(false),
            LINHA + 6.0,
            nomes.arquivos.len(),
            |ui, faixa| {
                for a in &nomes.arquivos[faixa] {
                    let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
                    let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA + 6.0), Sense::click());
                    if r.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
                    }
                    let (pasta, nome) = a.caminho.rsplit_once('/').unwrap_or(("", &a.caminho));
                    let marca = self.mudadas.get(&a.caminho).map(|m| m.estado.as_str());
                    let fim = rect.right() - if marca.is_some() { 22.0 } else { 6.0 };
                    texto_cortado(ui.painter(), pos2(rect.left() + 8.0, rect.top() + 10.0), nome, forte(13.0), p.texto, fim - rect.left() - 8.0);
                    texto_cortado(
                        ui.painter(),
                        pos2(rect.left() + 8.0, rect.top() + 23.0),
                        pasta,
                        FontId::proportional(11.5),
                        p.suave,
                        fim - rect.left() - 8.0,
                    );
                    if let Some(m) = marca {
                        ui.painter().text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, m, forte(11.5), cor_da_mudanca(m));
                    }
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&a.caminho).clicked() {
                        abrir = Some(a.caminho.clone());
                    }
                }
            },
        );
        if nomes.mais {
            ui.label(egui::RichText::new("Mostrando os melhores; continue digitando.").size(11.5).color(p.suave));
        }
        if let Some(c) = abrir {
            self.abrir(&ctx, &c, None, false);
        }
    }

    fn lista_mudancas(&mut self, ui: &mut egui::Ui) -> Option<PedidoGaveta> {
        let p = cores();
        let ctx = ui.ctx().clone();
        let pedido = if matches!(self.origem, api::Origem::Tarefa(_)) { self.faixa_github(ui) } else { None };
        let m = match &self.mudancas {
            Estado::Pronto(m) => m,
            Estado::Erro(e) => {
                aviso(ui, e, true);
                return pedido;
            }
            _ => {
                tema::esqueleto(ui.painter(), Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 14.0)), tema::RAIO_ETIQUETA);
                return pedido;
            }
        };
        ui.label(egui::RichText::new(format!("Contra {}, com o que ainda não está em commit", m.base)).size(11.5).color(p.suave));
        ui.add_space(4.0);
        if m.arquivos.is_empty() {
            aviso(ui, "Nada mudou por aqui ainda.", false);
            return pedido;
        }
        let aberto = self.arvore.aberto().map(str::to_string);
        let mut abrir = None;
        tema::linhas_coladas(ui, egui::ScrollArea::vertical().id_salt(("mudou", self.origem)).auto_shrink(false), LINHA, m.arquivos.len(), |ui, faixa| {
            for a in &m.arquivos[faixa] {
                let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
                let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA), Sense::click());
                if aberto.as_deref() == Some(a.caminho.as_str()) {
                    ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), tema::fundo_escolhido());
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
                }
                let y = rect.center().y;
                ui.painter().text(pos2(rect.left() + 8.0, y), Align2::LEFT_CENTER, &a.estado, forte(11.5), cor_da_mudanca(&a.estado));
                let contagem = if a.binario || (a.mais == 0 && a.menos == 0) { String::new() } else { format!("+{} −{}", a.mais, a.menos) };
                let g = ui.painter().layout_no_wrap(contagem, FontId::proportional(11.5), p.suave);
                let largura_contagem = g.size().x;
                ui.painter().galley(pos2(rect.right() - 6.0 - largura_contagem, y - g.size().y / 2.0), g, p.suave);
                let largura_nome = rect.width() - 30.0 - largura_contagem - 10.0;
                tema::texto_sem_inicio(ui.painter(), pos2(rect.left() + 24.0, y - 8.0), &a.caminho, FontId::proportional(13.0), p.texto, largura_nome);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&a.caminho).clicked() {
                    abrir = Some((a.caminho.clone(), a.estado != "D"));
                }
            }
        });
        if m.mais {
            ui.label(egui::RichText::new("Mostrando os primeiros 500.").size(11.5).color(p.suave));
        }
        if let Some((c, existe)) = abrir {
            // Apagado: só o diff (não há arquivo para mostrar).
            self.abrir(&ctx, &c, None, true);
            if !existe {
                self.ver_diff = true;
            }
        }
        pedido
    }

    /// A faixa da branch no alto do "Mudou": o nome dela e, à direita, os
    /// checks do PR; embaixo a situação (enviada, PR aberto, commits novos)
    /// e o que dá para fazer: enviar a branch e abrir o PR no GitHub, ver o
    /// PR. Só aparece com um origin e a tarefa numa branch própria.
    fn faixa_github(&mut self, ui: &mut egui::Ui) -> Option<PedidoGaveta> {
        let p = cores();
        let ctx = ui.ctx().clone();
        if let Some(endereco) = self.abrir_depois.take() {
            return Some(PedidoGaveta::AbrirLink(endereco));
        }
        let g = match &self.github {
            Estado::Pronto(g) if g.origin && !g.branch.is_empty() && g.branch != g.base => g.clone(),
            _ => return None,
        };
        let mut pedido = None;
        let largura = ui.available_width() - registro::MARGEM_ROLAGEM;

        // A branch e, à direita, o resultado dos checks ou o botão de atualizar.
        let (rect, _) = ui.allocate_exact_size(vec2(largura, 22.0), Sense::hover());
        let y = rect.center().y;
        let mut direita = rect.right();
        let atualizar = tema::botao_icone_em(
            ui,
            Rect::from_center_size(pos2(direita - 10.0, y), vec2(20.0, 20.0)),
            Id::new(("github-atualizar", self.origem)),
            tema::Icone::Atualizar,
        );
        if atualizar.on_hover_text("Atualizar").clicked() {
            self.pedir_github(&ctx);
        }
        direita -= 26.0;
        if let Some(pr) = &g.pr {
            let (texto, cor) = match pr.checks.resumo.as_str() {
                "ok" => ("checks ok".to_string(), p.ok),
                "falhou" => (if pr.checks.falhou == 1 { "1 check falhou".to_string() } else { format!("{} checks falharam", pr.checks.falhou) }, p.erro),
                "rodando" => ("checks rodando".to_string(), p.alerta),
                _ => (String::new(), p.suave),
            };
            if !texto.is_empty() {
                let gal = ui.painter().layout_no_wrap(texto, FontId::proportional(11.5), cor);
                direita -= gal.size().x;
                let caixa = Rect::from_min_size(pos2(direita - 18.0, rect.top()), vec2(gal.size().x + 18.0, rect.height()));
                ui.painter().galley(pos2(direita, y - gal.size().y / 2.0), gal, cor);
                ui.painter().circle_filled(pos2(direita - 8.0, y), 3.0, cor);
                let c = &pr.checks;
                ui.interact(caixa, Id::new(("github-checks", self.origem)), Sense::hover())
                    .on_hover_text(format!("{} ok · {} com falha · {} rodando, de {}", c.ok, c.falhou, c.rodando, c.total));
                direita -= 18.0;
            }
        }
        let ramo = tema::cortar(ui.painter(), &g.branch, egui::TextFormat::simple(forte(12.0), p.texto), (direita - rect.left() - 4.0).max(24.0), 1, true);
        ui.painter().galley(pos2(rect.left(), y - ramo.size().y / 2.0), ramo, p.texto);

        // A situação, em uma linha.
        let commits = |n: usize| if n == 1 { "1 commit".to_string() } else { format!("{n} commits") };
        let situacao = match &g.pr {
            Some(pr) => {
                let mut t = format!("PR #{} {}", pr.numero, pr.estado);
                if g.a_enviar > 0 {
                    t.push_str(&format!(" · {} ainda não enviado{}", commits(g.a_enviar), if g.a_enviar == 1 { "" } else { "s" }));
                }
                t
            }
            None if g.enviada && g.a_enviar > 0 => format!("enviada · {} novo{} depois", commits(g.a_enviar), if g.a_enviar == 1 { "" } else { "s" }),
            None if g.enviada => format!("enviada ao {}", if g.repositorio.is_empty() { "origin" } else { "GitHub" }),
            None if g.a_enviar > 0 => format!("{} a enviar", commits(g.a_enviar)),
            None => "sem commits a enviar".to_string(),
        };
        let r = ui.label(egui::RichText::new(situacao).size(11.5).color(p.suave));
        if g.enviada && g.pr.is_none() && !g.gh && !g.repositorio.is_empty() {
            r.on_hover_text("Para ver o PR e os checks aqui, instale o gh (a linha de comando do GitHub) e entre com gh auth login.");
        }
        if let Some(e) = &self.erro_envio {
            aviso(ui, e, true);
        } else if !g.aviso.is_empty() && !g.aviso.starts_with("O origin não está no GitHub") {
            aviso(ui, &g.aviso, false);
        }

        // O que dá para fazer.
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let pode = !self.enviando;
            match &g.pr {
                Some(pr) => {
                    let dica = if pr.titulo.is_empty() { pr.url.clone() } else { pr.titulo.clone() };
                    if tema::botao_secundario_com(ui, "Ver o PR", !pr.url.is_empty()).on_hover_text(dica).clicked() {
                        pedido = Some(PedidoGaveta::AbrirLink(pr.url.clone()));
                    }
                    if g.a_enviar > 0 && tema::botao_secundario_com(ui, if self.enviando { "Enviando…" } else { "Enviar" }, pode).clicked() {
                        self.enviar(&ctx, false);
                    }
                }
                None if g.enviada => {
                    if !g.comparar.is_empty()
                        && tema::botao_secundario(ui, "Abrir o PR").on_hover_text("Abre a página do GitHub para criar o PR desta branch").clicked()
                    {
                        pedido = Some(PedidoGaveta::AbrirLink(g.comparar.clone()));
                    }
                    // Sem o gh não dá para saber se o PR já existe: a lista do GitHub diz.
                    if !g.gh && !g.pulls.is_empty() && tema::link_com(ui, "PRs da branch", true).on_hover_text("Os PRs desta branch no GitHub").clicked() {
                        pedido = Some(PedidoGaveta::AbrirLink(g.pulls.clone()));
                    }
                    if g.a_enviar > 0 && tema::botao_secundario_com(ui, if self.enviando { "Enviando…" } else { "Enviar" }, pode).clicked() {
                        self.enviar(&ctx, false);
                    }
                }
                None if g.a_enviar > 0 => {
                    let rotulo = if self.enviando {
                        "Enviando…"
                    } else if g.comparar.is_empty() {
                        "Enviar a branch"
                    } else {
                        "Enviar e abrir o PR"
                    };
                    let dica = if g.comparar.is_empty() { "git push ao origin" } else { "git push ao origin e a página do GitHub para criar o PR" };
                    if tema::botao_secundario_com(ui, rotulo, pode).on_hover_text(dica).clicked() {
                        self.enviar(&ctx, !g.comparar.is_empty());
                    }
                }
                None => {}
            }
        });
        ui.add_space(8.0);
        ui.painter().hline(ui.cursor().x_range(), ui.cursor().top() - 4.0, Stroke::new(1.0, p.borda));
        ui.add_space(6.0);
        pedido
    }

    fn coluna_meio(&mut self, ui: &mut egui::Ui, editor: Option<&str>) -> Option<PedidoGaveta> {
        let p = cores();
        let ctx = ui.ctx().clone();
        if self.ver_paginas
            && let Some(pg) = &mut self.paginas
        {
            pg.meio(ui);
            return None;
        }
        let Some(caminho) = self.arvore.aberto().map(str::to_string) else {
            self.comeco(ui);
            return None;
        };
        let Some(info) = self.arvore.info_da_previa() else {
            self.comeco(ui);
            return None;
        };
        // A linha da aba, como num editor: a aba com o ícone, o nome e o ×;
        // à direita, Ler ou Código (markdown), Mudanças (se mudou) e o menu.
        let mut pedido = None;
        let mudanca = self.mudadas.get(&caminho).map(|m| m.estado.clone());
        let topo = ui.cursor().top();
        let (faixa, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let mut barra =
            ui.new_child(egui::UiBuilder::new().id_salt(("aba-arquivo", self.origem)).max_rect(faixa).layout(egui::Layout::left_to_right(egui::Align::Center)));
        barra.spacing_mut().item_spacing.x = 6.0;
        let nome = caminho.rsplit('/').next().unwrap_or(&caminho).to_string();
        let g = barra.painter().layout_no_wrap(nome.clone(), FontId::proportional(13.0), p.texto);
        let largura_aba = (g.size().x + 30.0 + 24.0).min(faixa.width() * 0.6);
        let (aba, r) = barra.allocate_exact_size(vec2(largura_aba, 30.0), Sense::hover());
        barra.painter().rect(
            aba,
            CornerRadius { nw: tema::RAIO_ETIQUETA, ne: tema::RAIO_ETIQUETA, sw: 0, se: 0 },
            p.terminal_fundo,
            Stroke::new(1.0, p.borda),
            StrokeKind::Inside,
        );
        barra.painter().rect_filled(Rect::from_min_size(aba.min + vec2(1.0, 0.0), vec2(aba.width() - 2.0, 2.0)), CornerRadius::ZERO, p.destaque);
        gaveta::icone_da_entrada(barra.painter(), pos2(aba.left() + 14.0, aba.center().y), &nome, false, false, false);
        texto_cortado(barra.painter(), pos2(aba.left() + 26.0, aba.center().y), &nome, FontId::proportional(13.0), p.texto, aba.width() - 26.0 - 24.0);
        let x = Rect::from_center_size(pos2(aba.right() - 13.0, aba.center().y), vec2(20.0, 20.0));
        let fechar =
            barra.interact(x, barra.id().with("fechar-aba"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Fechar (Esc)");
        tema::desenhar_icone(barra.painter(), x.center(), tema::Icone::Fechar, if fechar.hovered() { p.texto } else { p.suave });
        let mut dica = caminho.clone();
        if !info.meta.is_empty() {
            dica = format!("{dica}\n{}", info.meta);
        }
        if info.cortado {
            dica.push_str("\nMostrando os primeiros 256 KB");
        }
        r.on_hover_text(dica);
        let mut trocar_diff = None;
        let mut ler = None;
        barra.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // O menu das ações.
            let menu = tema::botao_icone(ui, tema::Icone::Mais, 28.0).on_hover_text("Abrir no editor, no sistema, citar");
            egui::Popup::menu(&menu).show(|ui| {
                ui.set_min_width(220.0);
                let pronta = !info.absoluto.is_empty();
                if let Some(nome_editor) = editor
                    && tema::opcao_menu_com(ui, &format!("Abrir no {nome_editor}"), None, pronta)
                {
                    pedido = Some(PedidoGaveta::AbrirNoEditor(info.absoluto.clone(), info.linha));
                    ui.close();
                }
                if crate::sistema::abre_no_sistema(&nome) && tema::opcao_menu_com(ui, "Abrir no sistema", None, pronta) {
                    pedido = Some(PedidoGaveta::AbrirNoSistema(info.absoluto.clone()));
                    ui.close();
                }
                if tema::opcao_menu_com(ui, "Citar na mensagem", None, true) {
                    pedido = Some(PedidoGaveta::Citar(format!("@{caminho}")));
                    ui.close();
                }
            });
            if let Some(estado) = &mudanca {
                let rotulo = match estado.as_str() {
                    "A" => "Novo",
                    "D" => "Apagado",
                    _ => "Mudanças",
                };
                if tema::chip_alternar(ui, rotulo, self.ver_diff).on_hover_text("O diff contra a branch base").clicked() {
                    trocar_diff = Some(!self.ver_diff);
                }
            }
            if info.texto && !self.ver_diff {
                crate::leitura::botao_tema(ui);
            }
            if info.markdown
                && !self.ver_diff
                && let Some(i) = tema::segmentado(ui, &["Ler", "Código"], usize::from(!info.ler))
            {
                ler = Some(i == 0);
            }
        });
        let _ = topo;
        if fechar.clicked() || (ui.input(|i| i.key_pressed(Key::Escape)) && ui.ctx().memory(|m| m.focused().is_none())) {
            self.arvore.fechar_previa();
            self.ver_diff = false;
            return pedido;
        }
        if let Some(l) = ler {
            self.arvore.ler_markdown(l);
        }
        match trocar_diff {
            Some(true) => {
                self.ver_diff = true;
                self.pedir_diff(&ctx, &caminho, false);
            }
            Some(false) => self.ver_diff = false,
            None => {}
        }
        if self.ver_diff {
            // O diff que veio é de outro arquivo (a árvore abriu outro): pede o deste.
            if self.diff.as_ref().is_none_or(|(c, _)| *c != caminho) {
                self.pedir_diff(&ctx, &caminho, false);
            }
            return self.diff(ui, &caminho, editor).or(pedido);
        }
        // O conteúdo vai de borda a borda da coluna (a margem de 12 de
        // dentro é desfeita; o recorte da coluna segura 2 px).
        let max = ui.max_rect();
        let corpo = Rect::from_min_max(pos2(max.left() - 10.0, ui.cursor().top()), pos2(max.right() + 10.0, max.bottom() + 10.0));
        self.arvore.mostrar_previa(ui, corpo);
        ui.allocate_rect(corpo, Sense::hover());
        pedido
    }

    /// O meio sem arquivo aberto. No centro, um bloco com as três buscas
    /// (cada uma com a tecla) e uma lista curta: os abertos há pouco nesta
    /// tarefa ou, antes de abrir algum, os que mudaram nesta branch. No pé,
    /// as teclas da árvore.
    fn comeco(&mut self, ui: &mut egui::Ui) {
        let p = cores();
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        let largura = (area.width() - 48.0).clamp(220.0, 440.0);
        let mudou = self.quantas_mudaram();
        // A lista: (caminho, a marca do que mudou).
        let (titulo_lista, lista): (&str, Vec<(String, Option<String>)>) = if self.recentes.is_empty() {
            let mudadas = match &self.mudancas {
                Estado::Pronto(m) => m.arquivos.iter().take(RECENTES).map(|a| (a.caminho.clone(), Some(a.estado.clone()))).collect(),
                _ => Vec::new(),
            };
            ("Mudou nesta branch", mudadas)
        } else {
            let lista = self.recentes.iter().map(|c| (c.clone(), self.mudadas.get(c).map(|m| m.estado.clone()))).collect();
            ("Abertos há pouco", lista)
        };
        const ACAO: f32 = 30.0;
        const ITEM: f32 = 38.0;
        let altura_lista = if lista.is_empty() { 0.0 } else { 22.0 + 18.0 + lista.len() as f32 * ITEM };
        let altura = 22.0 + 20.0 + 14.0 + 3.0 * ACAO + altura_lista;
        let topo = (area.center().y - altura / 2.0).max(area.top() + 8.0);
        let x = area.center().x - largura / 2.0;
        let pintor = ui.painter().clone();
        pintor.text(pos2(x, topo), Align2::LEFT_TOP, "Nenhum arquivo aberto", forte(15.0), p.texto);
        pintor.text(pos2(x, topo + 22.0), Align2::LEFT_TOP, "Escolha um na árvore ou comece por aqui. Aqui é só leitura.", FontId::proportional(12.5), p.suave);
        let mut y = topo + 22.0 + 20.0 + 14.0;
        let n_mudou = match mudou {
            Some(0) => "nada ainda".to_string(),
            Some(1) => "1 arquivo".to_string(),
            Some(n) => format!("{n} arquivos"),
            None => String::new(),
        };
        let acoes: [(&str, &[&str], &str); 3] = [
            ("Buscar arquivo pelo nome", &["Ctrl", "P"], ""),
            ("Buscar um texto no código", &["Ctrl", "Shift", "F"], ""),
            ("Ver o que mudou nesta branch", &[], &n_mudou),
        ];
        let mut escolhida = None;
        for (i, (texto, teclas, detalhe)) in acoes.iter().enumerate() {
            let rect = Rect::from_min_size(pos2(x, y), vec2(largura, ACAO));
            let r = ui.interact(rect, Id::new(("comeco-acao", self.origem, i)), Sense::click());
            if r.hovered() {
                pintor.rect_filled(rect.expand2(vec2(8.0, 0.0)), CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
            }
            pintor.text(pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, *texto, FontId::proportional(13.5), p.texto);
            let mut fim = rect.right();
            for t in teclas.iter().rev() {
                fim = tecla_pintada(&pintor, pos2(fim, rect.center().y), t).left() - 6.0;
            }
            if !detalhe.is_empty() {
                pintor.text(pos2(fim, rect.center().y), Align2::RIGHT_CENTER, *detalhe, FontId::proportional(12.5), p.suave);
            }
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                escolhida = Some(i);
            }
            y += ACAO;
        }
        match escolhida {
            Some(0) => self.focar_nome(),
            Some(1) => self.focar_texto(),
            Some(2) => {
                self.so_mudou = true;
                self.nome.clear();
                self.nomes = Estado::Nada;
            }
            _ => {}
        }
        let mut abrir = None;
        if !lista.is_empty() {
            y += 22.0;
            pintor.text(pos2(x, y), Align2::LEFT_TOP, titulo_lista.to_uppercase(), tema::fonte_secao(), p.suave);
            y += 18.0;
            for (i, (caminho, marca)) in lista.iter().enumerate() {
                let rect = Rect::from_min_size(pos2(x, y), vec2(largura, ITEM));
                let r = ui.interact(rect, Id::new(("comeco-item", self.origem, i)), Sense::click());
                if r.hovered() {
                    pintor.rect_filled(rect.expand2(vec2(8.0, 0.0)), CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
                }
                let (pasta, nome) = caminho.rsplit_once('/').unwrap_or(("", caminho));
                let fim = rect.right() - if marca.is_some() { 22.0 } else { 0.0 };
                texto_cortado(&pintor, pos2(rect.left(), rect.top() + 12.0), nome, forte(13.0), p.texto, fim - rect.left());
                texto_cortado(&pintor, pos2(rect.left(), rect.top() + 27.0), pasta, FontId::proportional(11.5), p.suave, fim - rect.left());
                if let Some(m) = marca {
                    pintor.text(pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER, m, forte(11.5), cor_da_mudanca(m));
                }
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(caminho).clicked() {
                    abrir = Some((caminho.clone(), marca.as_deref() == Some("D")));
                }
                y += ITEM;
            }
        }
        if let Some((c, apagada)) = abrir {
            // Apagado nesta branch: só o diff (não há arquivo para mostrar).
            self.abrir(&ctx, &c, None, apagada);
        }
        // As teclas da árvore, no pé, quando sobra lugar.
        if area.bottom() - (topo + altura) > 56.0 {
            let dicas: [(&[&str], &str); 4] =
                [(&["↑", "↓"], "andam na árvore"), (&["→"], "abre a pasta"), (&["Enter"], "abre"), (&["Backspace"], "sobe a pasta")];
            let fonte = FontId::proportional(11.5);
            let mut larguras = Vec::with_capacity(dicas.len());
            let mut total = 0.0;
            for (teclas, texto) in &dicas {
                let mut l = pintor.layout_no_wrap((*texto).to_string(), fonte.clone(), p.suave).size().x;
                for t in teclas.iter() {
                    l += largura_tecla(&pintor, t) + 4.0;
                }
                larguras.push(l);
                total += l;
            }
            let vao = 16.0;
            total += vao * (dicas.len() as f32 - 1.0);
            if total <= area.width() - 24.0 {
                let mut x = area.center().x - total / 2.0;
                let yc = area.bottom() - 22.0;
                for ((teclas, texto), l) in dicas.iter().zip(larguras) {
                    let mut xi = x;
                    for t in teclas.iter() {
                        let r = tecla_pintada(&pintor, pos2(xi + largura_tecla(&pintor, t), yc), t);
                        xi = r.right() + 4.0;
                    }
                    pintor.text(pos2(xi, yc), Align2::LEFT_CENTER, *texto, fonte.clone(), p.suave);
                    x += l + vao;
                }
            }
        }
    }

    fn diff(&mut self, ui: &mut egui::Ui, caminho: &str, editor: Option<&str>) -> Option<PedidoGaveta> {
        let p = cores();
        let ctx = ui.ctx().clone();
        let Some((_, estado)) = &self.diff else { return None };
        let mut pedido = None;
        let mut mostrar = false;
        ui.add_space(6.0);
        match estado {
            Estado::Nada | Estado::Carregando => tema::esqueleto(ui.painter(), ui.available_rect_before_wrap(), tema::RAIO_CONTROLE),
            Estado::Erro(e) => aviso(ui, e, true),
            Estado::Pronto(d) => {
                let (mais, menos) = d.linhas.iter().fold((0, 0), |(a, b), l| (a + usize::from(l.tipo == "mais"), b + usize::from(l.tipo == "menos")));
                let primeira = d.linhas.iter().find(|l| l.tipo == "mais" || l.tipo == "menos").map(|l| l.nova.max(1));
                ui.horizontal(|ui| {
                    ui.set_height(30.0);
                    let resumo = match d.tipo.as_str() {
                        "diff" => format!("Contra {} · +{mais} −{menos}", d.base),
                        _ => format!("Contra {}", d.base),
                    };
                    ui.label(egui::RichText::new(resumo).size(12.5).color(p.suave));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(nome) = editor
                            && tema::botao_secundario_com(ui, &format!("Abrir no {nome}"), !d.caminho_absoluto.is_empty())
                                .on_hover_text("Abrir no editor, na primeira mudança")
                                .clicked()
                        {
                            pedido = Some(PedidoGaveta::AbrirNoEditor(d.caminho_absoluto.clone(), primeira));
                        }
                    });
                });
                ui.add_space(4.0);
                match d.tipo.as_str() {
                    "diff" => linhas_do_diff(ui, &d.linhas, d.cortado, caminho),
                    "igual" => aviso(ui, &format!("Este arquivo está igual em {}.", d.base), false),
                    "binario" => aviso(ui, "Arquivo binário: sem diff para mostrar.", false),
                    "sensivel" => {
                        aviso(ui, "Este arquivo pode ter senhas ou chaves, e a tela pode estar compartilhada.", false);
                        ui.add_space(8.0);
                        mostrar = tema::botao_secundario(ui, "Mostrar mesmo assim").clicked();
                    }
                    _ => {}
                }
            }
        }
        if mostrar {
            self.pedir_diff(&ctx, caminho, true);
        }
        pedido
    }

    /// Os achados da busca no código, por arquivo, com a linha e o trecho.
    fn resultados_texto(&mut self, ui: &mut egui::Ui) {
        let p = cores();
        let ctx = ui.ctx().clone();
        let achados = match &self.achados {
            Estado::Nada => return,
            Estado::Carregando => {
                tema::esqueleto(ui.painter(), Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 14.0)), tema::RAIO_ETIQUETA);
                return;
            }
            Estado::Erro(e) => {
                aviso(ui, e, true);
                return;
            }
            Estado::Pronto(a) => a,
        };
        if achados.achados.is_empty() {
            aviso(ui, "Nada encontrado.", false);
            return;
        }
        let fileiras = agrupar(&achados.achados);
        let arquivos = fileiras.iter().filter(|f| matches!(f, Fileira::Arquivo(_))).count();
        let total = achados.achados.len();
        let resumo = format!(
            "{total}{} {} em {arquivos} {}",
            if achados.mais { "+" } else { "" },
            if total == 1 { "linha" } else { "linhas" },
            if arquivos == 1 { "arquivo" } else { "arquivos" }
        );
        ui.label(egui::RichText::new(resumo).size(11.5).color(p.suave));
        ui.add_space(4.0);
        let termo = self.texto_pedido.clone();
        let maiusculas = self.maiusculas;
        let mut abrir = None;
        tema::linhas_coladas(
            ui,
            egui::ScrollArea::vertical().id_salt(("achados", self.origem)).auto_shrink(false),
            LINHA_ACHADO,
            fileiras.len(),
            |ui, faixa| {
                for f in &fileiras[faixa] {
                    let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
                    match *f {
                        Fileira::Arquivo(i) => {
                            let (rect, _) = ui.allocate_exact_size(vec2(largura, LINHA_ACHADO), Sense::hover());
                            let c = &achados.achados[i].caminho;
                            tema::texto_sem_inicio(ui.painter(), pos2(rect.left() + 2.0, rect.center().y - 8.0), c, forte(12.5), p.texto, rect.width() - 4.0);
                        }
                        Fileira::Achado(i) => {
                            let a = &achados.achados[i];
                            let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA_ACHADO), Sense::click());
                            if r.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce);
                            }
                            let y = rect.center().y;
                            ui.painter().text(pos2(rect.left() + 34.0, y), Align2::RIGHT_CENTER, a.linha.to_string(), FontId::monospace(11.0), p.suave);
                            let job = trecho_marcado(&a.texto, &termo, maiusculas, rect.width() - 46.0);
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(pos2(rect.left() + 42.0, y - g.size().y / 2.0), g, p.texto);
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                abrir = Some((a.caminho.clone(), a.linha));
                            }
                        }
                    }
                }
            },
        );
        if achados.mais {
            ui.label(egui::RichText::new("Mostrando as primeiras 200 linhas.").size(11.5).color(p.suave));
        }
        if let Some((c, linha)) = abrir {
            self.abrir(&ctx, &c, Some(linha), false);
        }
    }
}

/// A fonte de uma tecla desenhada: uma letra sozinha vai na fonte do texto
/// (o "O" na monoespaçada parece zero), o resto na monoespaçada.
fn fonte_da_tecla(texto: &str) -> FontId {
    let letra = texto.chars().count() == 1 && texto.chars().all(char::is_alphabetic);
    if letra { forte(12.0) } else { FontId::monospace(12.0) }
}

fn largura_tecla(pintor: &egui::Painter, texto: &str) -> f32 {
    (pintor.layout_no_wrap(texto.to_owned(), fonte_da_tecla(texto), cores().texto).size().x + 14.0).max(22.0)
}

/// Uma tecla desenhada pelo pintor (como `tema::tecla`, sem ocupar a `ui`),
/// com o canto direito em `direita`, centrada na altura. Devolve o retângulo.
fn tecla_pintada(pintor: &egui::Painter, direita: egui::Pos2, texto: &str) -> Rect {
    let p = cores();
    let largura = largura_tecla(pintor, texto);
    let rect = Rect::from_min_size(pos2(direita.x - largura, direita.y - 10.0), vec2(largura, 20.0));
    pintor.rect(rect, CornerRadius::same(tema::RAIO_ETIQUETA), p.superficie, Stroke::new(1.0, p.borda), StrokeKind::Inside);
    let g = pintor.layout_no_wrap(texto.to_owned(), fonte_da_tecla(texto), p.texto);
    pintor.galley(rect.center() - g.size() / 2.0, g, p.texto);
    rect
}

/// O fundo de cada coluna: um painel suave dentro do cartão.
fn painel(ui: &egui::Ui, r: Rect) {
    let p = cores();
    ui.painter().rect(r, CornerRadius::same(tema::RAIO_SUPERFICIE), p.superficie, Stroke::new(1.0, p.borda.gamma_multiply(0.7)), StrokeKind::Inside);
}

/// Um aviso curto na coluna (o erro do núcleo em vermelho).
fn aviso(ui: &mut egui::Ui, texto: &str, erro: bool) {
    let p = cores();
    let cor = if erro { p.erro } else { p.suave };
    ui.add(egui::Label::new(egui::RichText::new(texto).size(12.5).color(cor)).wrap());
}

/// As linhas achadas agrupadas por arquivo, na ordem em que vieram.
fn agrupar(achados: &[api::Achado]) -> Vec<Fileira> {
    let mut fileiras = Vec::with_capacity(achados.len() + 8);
    for (i, a) in achados.iter().enumerate() {
        if i == 0 || achados[i - 1].caminho != a.caminho {
            fileiras.push(Fileira::Arquivo(i));
        }
        fileiras.push(Fileira::Achado(i));
    }
    fileiras
}

/// O trecho em uma linha, com o termo marcado (fundo âmbar).
fn trecho_marcado(texto: &str, termo: &str, maiusculas: bool, largura: f32) -> egui::text::LayoutJob {
    let p = cores();
    let fonte = FontId::monospace(11.5);
    let normal = egui::TextFormat::simple(fonte.clone(), p.texto);
    let marcado = egui::TextFormat { background: p.alerta.gamma_multiply(0.3), ..egui::TextFormat::simple(fonte, p.texto) };
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = largura.max(20.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    for (parte, achou) in partes_do_termo(texto, termo, maiusculas) {
        job.append(parte, 0.0, if achou { marcado.clone() } else { normal.clone() });
    }
    job
}

/// Separa o texto nos pedaços com e sem o termo (sem diferenciar maiúsculas,
/// quando pedido). Só caracteres ASCII mudam de caixa, para os índices
/// continuarem os mesmos.
pub(crate) fn partes_do_termo<'a>(texto: &'a str, termo: &str, maiusculas: bool) -> Vec<(&'a str, bool)> {
    if termo.is_empty() {
        return vec![(texto, false)];
    }
    let (alvo, t) = if maiusculas { (texto.to_string(), termo.to_string()) } else { (texto.to_ascii_lowercase(), termo.to_ascii_lowercase()) };
    let mut partes = Vec::new();
    let mut inicio = 0;
    while let Some(i) = alvo[inicio..].find(&t) {
        let i = inicio + i;
        if i > inicio {
            partes.push((&texto[inicio..i], false));
        }
        partes.push((&texto[i..i + t.len()], true));
        inicio = i + t.len();
    }
    if inicio < texto.len() {
        partes.push((&texto[inicio..], false));
    }
    partes
}

/// O diff: o número de antes e o de depois, o sinal e o texto, com o fundo
/// verde no que entrou e vermelho no que saiu. Só as linhas visíveis.
fn linhas_do_diff(ui: &mut egui::Ui, linhas: &[api::LinhaDiff], cortado: bool, caminho: &str) {
    let p = cores();
    let area = ui.available_rect_before_wrap();
    ui.painter().rect(area, CornerRadius::same(tema::RAIO_CONTROLE), p.terminal_fundo, Stroke::new(1.0, p.borda), StrokeKind::Inside);
    let maior = linhas.iter().map(|l| l.antiga.max(l.nova)).max().unwrap_or(1);
    let calha = maior.to_string().len() as f32 * 7.5 + 12.0;
    let fonte = FontId::monospace(12.5);
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(0.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    filho.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    tema::linhas_coladas(
        &mut filho,
        egui::ScrollArea::both().id_salt(("diff", caminho)).auto_shrink(false),
        LINHA_DIFF,
        linhas.len() + usize::from(cortado),
        |ui, faixa| {
            for n in faixa {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(2.0 * calha + 24.0), LINHA_DIFF), Sense::hover());
                let Some(l) = linhas.get(n) else {
                    ui.painter().text(
                        pos2(r.left() + 12.0, r.center().y),
                        Align2::LEFT_CENTER,
                        "O diff continua: abra no editor para ver tudo",
                        FontId::proportional(12.0),
                        p.suave,
                    );
                    continue;
                };
                let (fundo, sinal, cor) = match l.tipo.as_str() {
                    "mais" => (Some(p.ok.gamma_multiply(0.14)), "+", p.terminal_texto),
                    "menos" => (Some(p.erro.gamma_multiply(0.14)), "−", p.terminal_texto),
                    "trecho" => (Some(p.realce.gamma_multiply(0.6)), "", p.suave),
                    _ => (None, "", p.terminal_texto),
                };
                if let Some(f) = fundo {
                    ui.painter().rect_filled(r, CornerRadius::ZERO, f);
                }
                let numero = |v: usize| if v == 0 { String::new() } else { v.to_string() };
                ui.painter().text(pos2(r.left() + calha - 4.0, r.center().y), Align2::RIGHT_CENTER, numero(l.antiga), fonte.clone(), p.suave);
                ui.painter().text(pos2(r.left() + 2.0 * calha - 4.0, r.center().y), Align2::RIGHT_CENTER, numero(l.nova), fonte.clone(), p.suave);
                ui.painter().text(pos2(r.left() + 2.0 * calha + 6.0, r.center().y), Align2::LEFT_CENTER, sinal, fonte.clone(), cor);
                let g = ui.painter().layout_no_wrap(l.texto.clone(), fonte.clone(), cor);
                let largura = g.size().x;
                ui.painter().galley(pos2(r.left() + 2.0 * calha + 20.0, r.center().y - g.size().y / 2.0), g, cor);
                if largura + 2.0 * calha + 20.0 > r.width() {
                    ui.allocate_exact_size(vec2(largura + 2.0 * calha + 20.0, 0.0), Sense::hover());
                }
            }
        },
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn termo_marcado_sem_diferenciar_maiusculas() {
        assert_eq!(partes_do_termo("Total do Pedido", "pedido", false), vec![("Total do ", false), ("Pedido", true)]);
        assert_eq!(partes_do_termo("Total do Pedido", "pedido", true), vec![("Total do Pedido", false)]);
        assert_eq!(partes_do_termo("aXa", "a", false), vec![("a", true), ("X", false), ("a", true)]);
        // Acento não quebra os índices.
        assert_eq!(partes_do_termo("ação ação", "ção", false), vec![("a", false), ("ção", true), (" a", false), ("ção", true)]);
    }

    #[test]
    fn achados_agrupados_por_arquivo() {
        let a = |c: &str, l: usize| api::Achado { caminho: c.into(), linha: l, texto: String::new() };
        let f = agrupar(&[a("x.rs", 1), a("x.rs", 9), a("y.rs", 2)]);
        let tipos: Vec<char> = f.iter().map(|f| if matches!(f, Fileira::Arquivo(_)) { 'A' } else { 'l' }).collect();
        assert_eq!(tipos, vec!['A', 'l', 'l', 'A', 'l']);
    }
}
