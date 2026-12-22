//! Copiar do terminal com um clique: os blocos de código e os textos citados
//! da resposta do Claude Code ganham uma moldura com o botão de copiar, e a
//! última resposta de cada vez, um botão que a leva inteira.
//!
//! O que vai para a área de transferência é o original, da conversa que o
//! Claude Code guarda, e não o que está desenhado: o terminal quebra as linhas
//! na largura dele, põe um recuo em todas e perde a formatação. A tela só
//! serve para achar onde cada trecho está, comparando sem os espaços.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, CornerRadius, FontId, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::dados::AgenteTela;
use crate::lousa::markdown::{self, Bloco, Marcador};
use crate::registro::em_segundo_plano;
use crate::tema::{self, Icone};
use crate::{api, plano};

/// Quantas mensagens da conversa são lidas: o que ainda pode estar na tela.
const MENSAGENS: usize = 400;
/// Por quanto tempo o botão mostra que copiou, em segundos.
const AVISO: f64 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tipo {
    Codigo,
    /// Um texto citado ("> "): a mensagem pronta para mandar a alguém.
    Texto,
    /// A resposta inteira; na tela, só o começo dela é procurado.
    Resposta,
}

/// Um trecho da conversa que se copia inteiro.
#[derive(Clone, Debug, PartialEq)]
pub struct Trecho {
    pub tipo: Tipo,
    /// O nome na moldura: a língua do código, "texto" ou nada.
    rotulo: String,
    /// O que se copia, como texto puro.
    pub texto: String,
    /// O markdown de onde sai a versão formatada (vazio no código).
    markdown: String,
    /// As letras procuradas na tela.
    chave: String,
}

/// O que fica de uma linha para comparar. No código, tudo menos os espaços (o
/// terminal quebra e recua) e as marcas que o Claude Code põe na margem. No
/// texto, só letras e números: a tela não mostra os sinais do markdown.
fn letras(linha: &str, tipo: Tipo) -> String {
    match tipo {
        Tipo::Codigo => linha.chars().filter(|c| !c.is_whitespace() && !matches!(c, '●' | '⏺' | '▎')).collect(),
        Tipo::Texto | Tipo::Resposta => linha.chars().filter(|c| c.is_alphanumeric()).collect(),
    }
}

/// Os trechos das mensagens, sem repetir.
pub fn trechos(mensagens: &[api::MensagemSessao]) -> Vec<Trecho> {
    let mut lista: Vec<Trecho> = Vec::new();
    let mut juntar = |t: Trecho| {
        if !t.chave.is_empty() && !lista.contains(&t) {
            lista.push(t);
        }
    };
    for (i, m) in mensagens.iter().enumerate().filter(|(_, m)| m.tipo == "agente") {
        da_mensagem(&m.texto).into_iter().for_each(&mut juntar);
        // O que o agente diz entre uma ferramenta e outra é andamento: só a
        // última fala da vez é a resposta.
        if mensagens.get(i + 1).is_none_or(|m| m.tipo == "voce") {
            let comeco = m.texto.lines().filter(|l| !cerca(l.trim_start()).is_some_and(|c| c.0 > 0));
            let chave = comeco.map(|l| letras(&markdown::sem_links(l), Tipo::Resposta)).find(|l| !l.is_empty());
            juntar(Trecho { tipo: Tipo::Resposta, rotulo: String::new(), texto: m.texto.clone(), markdown: m.texto.clone(), chave: chave.unwrap_or_default() });
        }
    }
    lista
}

/// A cerca de um bloco de código: quantos sinais, qual e a língua.
fn cerca(linha: &str) -> Option<(usize, char, &str)> {
    let sinal = linha.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let resto = linha.trim_start_matches(sinal);
    let quantos = linha.len() - resto.len();
    (quantos >= 3 && !resto.contains('`')).then(|| (quantos, sinal, resto.trim()))
}

/// Os blocos de código e os textos citados de uma mensagem.
fn da_mensagem(texto: &str) -> Vec<Trecho> {
    let mut lista = Vec::new();
    let mut linhas = texto.lines().peekable();
    while let Some(linha) = linhas.next() {
        let aparada = linha.trim_start();
        if let Some((quantos, sinal, lingua)) = cerca(aparada) {
            let recuo = linha.len() - aparada.len();
            let mut codigo: Vec<&str> = Vec::new();
            for l in linhas.by_ref() {
                if cerca(l.trim_start()).is_some_and(|(n, s, resto)| n >= quantos && s == sinal && resto.is_empty()) {
                    break;
                }
                codigo.push(markdown::tirar_recuo(l, recuo));
            }
            let texto = codigo.join("\n");
            lista.push(Trecho {
                tipo: Tipo::Codigo,
                rotulo: lingua.split_whitespace().next().unwrap_or("código").to_string(),
                chave: letras(&texto, Tipo::Codigo),
                texto,
                markdown: String::new(),
            });
        } else if let Some(primeira) = citada(aparada) {
            let mut citacao = vec![primeira];
            while let Some(l) = linhas.peek().and_then(|l| citada(l.trim_start())) {
                citacao.push(l);
                linhas.next();
            }
            let puro: Vec<String> = citacao.iter().map(|l| markdown::texto_simples(&markdown::trechos(&markdown::sem_links(l)))).collect();
            let puro = puro.join("\n");
            lista.push(Trecho { tipo: Tipo::Texto, rotulo: "texto".into(), chave: letras(&puro, Tipo::Texto), texto: puro, markdown: citacao.join("\n") });
        }
    }
    lista
}

fn citada(linha: &str) -> Option<&str> {
    linha.strip_prefix('>').map(|r| r.strip_prefix(' ').unwrap_or(r).trim_end())
}

/// Onde um trecho está na tela: as linhas dele, da primeira à última.
#[derive(Clone, Debug, PartialEq)]
pub struct Achado {
    trecho: usize,
    primeira: usize,
    ultima: usize,
}

/// Segue `chave` pelas linhas a partir de `inicio`. Devolve a última linha
/// com letras e quantas letras (em bytes) casaram.
fn seguir(chave: &str, linhas: &[String], inicio: usize) -> Option<(usize, usize)> {
    let mut casado = 0;
    let mut ultima = None;
    for (i, l) in linhas.iter().enumerate().skip(inicio) {
        if casado == chave.len() || !chave[casado..].starts_with(l.as_str()) {
            break;
        }
        if !l.is_empty() {
            casado += l.len();
            ultima = Some(i);
        }
    }
    ultima.map(|u| (u, casado))
}

/// Com menos letras que isto, um pedaço de trecho (o resto fora da tela)
/// pode ser coincidência.
const PEDACO: usize = 20;
/// Um trecho que começou acima da tela é procurado só nas primeiras linhas: a
/// tela cheia do Claude Code prende ali o seu pedido e uma linha em branco.
const TOPO: usize = 3;

/// Acha os trechos nas linhas da tela, de cima para baixo.
pub fn achar(trechos: &[Trecho], tela: &[String]) -> Vec<Achado> {
    let justas: Vec<String> = tela.iter().map(|l| letras(l, Tipo::Codigo)).collect();
    let soltas: Vec<String> = tela.iter().map(|l| letras(l, Tipo::Texto)).collect();
    let mut achados = Vec::new();
    let mut livre = 0;
    for i in 0..tela.len() {
        // A resposta começa na linha da bolinha; de duas com o mesmo começo,
        // vale a mais nova.
        if tela[i].trim_start().starts_with(['●', '⏺'])
            && !soltas[i].is_empty()
            && let Some(n) =
                trechos.iter().rposition(|t| t.tipo == Tipo::Resposta && seguir(&t.chave, &soltas, i).is_some_and(|(_, n)| n == t.chave.len() || n >= PEDACO))
        {
            achados.push(Achado { trecho: n, primeira: i, ultima: i });
        }
        if i < livre {
            continue;
        }
        let mut melhor: Option<(usize, Achado)> = None;
        for (n, t) in trechos.iter().enumerate().filter(|(_, t)| t.tipo != Tipo::Resposta) {
            let linhas = if t.tipo == Tipo::Codigo { &justas } else { &soltas };
            if linhas[i].is_empty() {
                continue;
            }
            let do_comeco = seguir(&t.chave, linhas, i).filter(|(_, letras)| *letras == t.chave.len() || *letras >= PEDACO);
            let achado = do_comeco.or_else(|| {
                if i >= TOPO {
                    return None;
                }
                let depois = t.chave.match_indices(linhas[i].as_str()).filter(|(p, _)| *p > 0);
                depois.filter_map(|(p, _)| seguir(&t.chave[p..], linhas, i)).filter(|(_, letras)| *letras >= PEDACO).max_by_key(|(_, letras)| *letras)
            });
            if let Some((ultima, letras)) = achado
                && melhor.as_ref().is_none_or(|(m, _)| letras >= *m)
            {
                melhor = Some((letras, Achado { trecho: n, primeira: i, ultima }));
            }
        }
        if let Some((_, a)) = melhor {
            livre = a.ultima + 1;
            achados.push(a);
        }
    }
    achados
}

/// Os trechos na tela de um terminal. Só procura de novo quando a tela ou a
/// conversa mudam.
#[derive(Default)]
pub struct Destaques {
    trechos: Arc<Vec<Trecho>>,
    tela: Vec<String>,
    achados: Vec<Achado>,
}

/// Onde a grade do terminal está desenhada.
pub struct Grade {
    pub origem: egui::Pos2,
    pub letra: egui::Vec2,
    pub direita: f32,
}

impl Destaques {
    pub fn trocar(&mut self, trechos: Arc<Vec<Trecho>>) {
        if !Arc::ptr_eq(&self.trechos, &trechos) {
            self.trechos = trechos;
            self.achados = achar(&self.trechos, &self.tela);
        }
    }

    pub fn vazio(&self) -> bool {
        self.trechos.is_empty()
    }

    /// Desenha as molduras (antes do texto do terminal) e os botões. Devolve
    /// se algo foi copiado.
    pub fn mostrar(&mut self, ui: &mut egui::Ui, id: egui::Id, tela: Vec<String>, g: &Grade) -> bool {
        if self.tela != tela {
            self.tela = tela;
            self.achados = achar(&self.trechos, &self.tela);
        }
        let mut copiou = false;
        for (n, a) in self.achados.iter().enumerate() {
            let trecho = &self.trechos[a.trecho];
            let topo = g.origem.y + a.primeira as f32 * g.letra.y;
            // O Claude Code deixa uma linha em branco antes de cada bloco: é ali
            // que vai o cabeçalho, sem cobrir nada do que está escrito.
            let com_cabecalho = a.primeira > 0 && self.tela[a.primeira - 1].trim().is_empty();
            let faixa = Rect::from_min_max(
                pos2(g.origem.x, topo - if com_cabecalho { g.letra.y } else { 0.0 }),
                pos2(g.direita, topo + if com_cabecalho { 0.0 } else { g.letra.y }),
            );
            if trecho.tipo != Tipo::Resposta {
                self.moldura(ui, a, faixa.top(), com_cabecalho, g);
            }
            copiou |= botao(ui, id.with(("copiar", n)), faixa, trecho, com_cabecalho);
        }
        copiou
    }

    fn moldura(&self, ui: &egui::Ui, a: &Achado, topo: f32, com_cabecalho: bool, g: &Grade) {
        let p = tema::cores();
        let trecho = &self.trechos[a.trecho];
        let recuo = (a.primeira..=a.ultima).filter(|i| !self.tela[*i].trim().is_empty()).map(|i| self.tela[i].chars().take_while(|c| *c == ' ').count()).min();
        let esquerda = g.origem.x + (recuo.unwrap_or(0) as f32 - 1.0).max(0.0) * g.letra.x;
        let fundo = g.origem.y + (a.ultima as f32 + 1.0) * g.letra.y + 2.0;
        let caixa = Rect::from_min_max(pos2(esquerda, topo), pos2(g.direita, fundo));
        let pintor = ui.painter();
        pintor.rect(
            caixa,
            CornerRadius::same(6),
            tema::misturar(p.terminal_fundo, p.destaque, 0.08),
            Stroke::new(1.0, tema::misturar(p.terminal_fundo, p.destaque, 0.35)),
            StrokeKind::Inside,
        );
        if com_cabecalho {
            let pos = pos2(esquerda + g.letra.x, topo + g.letra.y / 2.0);
            pintor.text(pos, egui::Align2::LEFT_CENTER, &trecho.rotulo, FontId::proportional((g.letra.y * 0.62).min(11.0)), p.suave);
        }
    }
}

/// O botão no canto direito da faixa. Sem a linha em branco, ele fica sobre o
/// texto e leva um fundo.
fn botao(ui: &mut egui::Ui, id: egui::Id, faixa: Rect, trecho: &Trecho, solto: bool) -> bool {
    let p = tema::cores();
    let lado = faixa.height();
    let rect = Rect::from_min_size(pos2(faixa.right() - lado - 10.0, faixa.top()), vec2(lado + 8.0, lado));
    if !solto {
        ui.painter().rect_filled(rect, CornerRadius::same(4), p.terminal_fundo);
    }
    let agora = ui.input(|i| i.time);
    // A marca é do trecho, não da posição: a tela pode rolar logo depois.
    let marca = egui::Id::new(("copiado", trecho.tipo, trecho.texto.as_str()));
    let resta = ui.data(|d| d.get_temp::<f64>(marca)).map_or(0.0, |quando| quando + AVISO - agora);
    let copiado = resta > 0.0;
    let resposta = ui.interact(rect, id, egui::Sense::click());
    let (icone, cor) = if copiado {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(resta));
        (Icone::Check, p.ok)
    } else {
        (Icone::Duplicar, if resposta.hovered() { p.texto } else { p.suave })
    };
    tema::fundo_ao_passar(ui, &resposta, rect, 4, true);
    tema::desenhar_icone(ui.painter(), rect.center(), icone, cor);
    let nome = match trecho.tipo {
        Tipo::Codigo => "Copiar o código",
        Tipo::Texto => "Copiar o texto",
        Tipo::Resposta => "Copiar a resposta inteira",
    };
    resposta.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, nome));
    let clicou = resposta.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if copiado { "Copiado" } else { nome }).clicked();
    if clicou {
        ui.data_mut(|d| d.insert_temp(marca, agora));
        copiar(ui.ctx(), trecho);
    }
    clicou
}

/// O código vai como texto puro. O texto e a resposta levam também a versão
/// formatada: um e-mail ou um documento colam com negrito, listas e tabelas,
/// e quem só aceita texto recebe o texto.
fn copiar(ctx: &egui::Context, trecho: &Trecho) {
    // No Wayland a área de transferência da janela só leva texto.
    let so_texto = cfg!(test) || trecho.markdown.is_empty() || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if !so_texto
        && let Ok(mut area) = arboard::Clipboard::new()
        && area.set_html(html(&trecho.markdown), Some(trecho.texto.clone())).is_ok()
    {
        return;
    }
    ctx.copy_text(trecho.texto.clone());
}

fn escapar(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn html_dos_trechos(trechos: &[markdown::Trecho]) -> String {
    let um = |t: &markdown::Trecho| {
        let mut s = escapar(&t.texto);
        for (ligado, nome) in [(t.codigo, "code"), (t.italico, "em"), (t.negrito, "strong")] {
            if ligado {
                s = format!("<{nome}>{s}</{nome}>");
            }
        }
        s
    };
    trechos.iter().map(um).collect()
}

/// O markdown como HTML simples, para colar onde há formatação.
fn html(texto: &str) -> String {
    let mut s = String::new();
    // As listas abertas, de fora para dentro: o nível e se é numerada.
    let mut listas: Vec<(u8, bool)> = Vec::new();
    fn fechar(s: &mut String, lista: Option<(u8, bool)>) {
        if let Some((_, numerada)) = lista {
            s.push_str(if numerada { "</ol>" } else { "</ul>" });
        }
    }
    for bloco in markdown::ler_documento(texto) {
        if !matches!(bloco, Bloco::Item { .. } | Bloco::Vazio) {
            while !listas.is_empty() {
                fechar(&mut s, listas.pop());
            }
        }
        let linhas = |l: &[Vec<markdown::Trecho>]| l.iter().map(|t| html_dos_trechos(t)).collect::<Vec<_>>().join("<br>");
        match &bloco {
            Bloco::Vazio => {}
            Bloco::Titulo(n, t) => s.push_str(&format!("<h{n}>{}</h{n}>", html_dos_trechos(t))),
            Bloco::Paragrafo(l) => s.push_str(&format!("<p>{}</p>", linhas(l))),
            Bloco::Citacao(l) => s.push_str(&format!("<blockquote>{}</blockquote>", linhas(l))),
            Bloco::Regra => s.push_str("<hr>"),
            Bloco::Codigo(t) | Bloco::Diagrama { texto: t, .. } => s.push_str(&format!("<pre><code>{}</code></pre>", escapar(t))),
            Bloco::Item { nivel, marcador, trechos } => {
                let numerada = matches!(marcador, Marcador::Numero(_));
                while listas.last().is_some_and(|l| l.0 > *nivel || (l.0 == *nivel && l.1 != numerada)) {
                    fechar(&mut s, listas.pop());
                }
                if listas.last().is_none_or(|l| l.0 < *nivel) {
                    listas.push((*nivel, numerada));
                    match marcador {
                        // Um código no meio parte a lista: a contagem segue.
                        Marcador::Numero(n) => s.push_str(&format!("<ol start=\"{n}\">")),
                        _ => s.push_str("<ul>"),
                    }
                }
                let caixa = match marcador {
                    Marcador::Caixa(true) => "☑ ",
                    Marcador::Caixa(false) => "☐ ",
                    _ => "",
                };
                s.push_str(&format!("<li>{caixa}{}</li>", html_dos_trechos(trechos)));
            }
            Bloco::Tabela { cabecalho, linhas, .. } => {
                let fileira = |celulas: &[Vec<markdown::Trecho>], nome: &str| {
                    let c: String = celulas.iter().map(|c| format!("<{nome}>{}</{nome}>", html_dos_trechos(c))).collect();
                    format!("<tr>{c}</tr>")
                };
                s.push_str("<table border=\"1\">");
                if let Some(c) = cabecalho {
                    s.push_str(&fileira(c, "th"));
                }
                linhas.iter().for_each(|l| s.push_str(&fileira(l, "td")));
                s.push_str("</table>");
            }
        }
    }
    while !listas.is_empty() {
        fechar(&mut s, listas.pop());
    }
    s
}

#[derive(Default)]
struct DoAgente {
    marca: Option<plano::Marca>,
    pedindo: bool,
    trechos: Arc<Vec<Trecho>>,
}

/// Os trechos de cada agente. Como o plano, a conversa é pedida ao focar o
/// agente e quando algo dele muda, nunca por tempo.
pub struct Copias {
    agentes: HashMap<i64, DoAgente>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

type Resposta = (i64, Result<Vec<Trecho>, String>);

impl Default for Copias {
    fn default() -> Self {
        Copias { agentes: HashMap::new(), canal: mpsc::channel() }
    }
}

impl Copias {
    pub fn acompanhar(&mut self, ctx: &egui::Context, agente: &AgenteTela, contexto: i64) {
        while let Ok((id, resposta)) = self.canal.1.try_recv() {
            let Some(a) = self.agentes.get_mut(&id) else { continue };
            a.pedindo = false;
            // Sem resposta, ficam os trechos que já estavam.
            if let Ok(t) = resposta
                && *a.trechos != t
            {
                a.trechos = Arc::new(t);
            }
        }
        if agente.ferramenta != "claude" {
            return;
        }
        let marca = plano::marca(agente, contexto);
        let a = self.agentes.entry(agente.id).or_default();
        if !a.pedindo && a.marca.as_ref() != Some(&marca) {
            a.marca = Some(marca);
            a.pedindo = true;
            let id = agente.id;
            em_segundo_plano(&self.canal.0, ctx, move || (id, api::conversa_do_agente(id, MENSAGENS).map(|c| trechos(&c.mensagens))));
        }
    }

    pub fn do_agente(&self, agente: i64) -> Arc<Vec<Trecho>> {
        self.agentes.get(&agente).map(|a| a.trechos.clone()).unwrap_or_default()
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;

    /// Uma resposta fictícia e como o Claude Code 2.1.355 a desenha num
    /// terminal de 90 colunas.
    pub const RESPOSTA: &str = include_str!("../tests/dados/resposta-do-agente.md");
    pub const NO_TERMINAL: &str = include_str!("../tests/dados/resposta-no-terminal.ansi");

    fn fala(tipo: &str, texto: &str) -> api::MensagemSessao {
        api::MensagemSessao { tipo: tipo.into(), texto: texto.into(), ..Default::default() }
    }

    pub fn da_resposta() -> Vec<Trecho> {
        trechos(&[fala("voce", "Corrige o cupom"), fala("agente", RESPOSTA)])
    }

    /// O texto da tela, sem as cores.
    fn tela() -> Vec<String> {
        let sem_cor = |l: &str| {
            let mut partes = l.split('\u{1b}');
            let primeira = partes.next().unwrap_or_default().to_string();
            partes.fold(primeira, |s, p| s + p.split_once('m').map_or("", |(_, t)| t))
        };
        NO_TERMINAL.lines().map(sem_cor).collect()
    }

    /// O que se copia de cada achado, com a primeira linha dele na tela.
    fn copias(t: &[Trecho], tela: &[String]) -> Vec<(Tipo, String, String)> {
        achar(t, tela).iter().map(|a| (t[a.trecho].tipo, tela[a.primeira].trim().to_string(), t[a.trecho].texto.clone())).collect()
    }

    #[test]
    fn acha_cada_trecho_no_desenho_do_claude_code() {
        let t = da_resposta();
        let c = copias(&t, &tela());
        let tipos: Vec<Tipo> = c.iter().map(|c| c.0).collect();
        assert_eq!(tipos, [Tipo::Resposta, Tipo::Codigo, Tipo::Codigo, Tipo::Codigo, Tipo::Texto, Tipo::Codigo]);
        assert_eq!(c[0].2, RESPOSTA);
        // O comando que o terminal partiu em duas linhas sai numa só, sem recuo.
        assert!(c[1].2.starts_with("cd ~/projetos/loja-web && npm install\nnpm test -- desconto"));
        assert_eq!(c[1].2.lines().count(), 2);
        // O recuo de dentro do código fica como o agente escreveu, até o tab.
        assert!(c[2].2.contains("\n    return { total: subtotal, sobra: cupom.valor };\n  }\n\treturn"));
        // O recuo do item da lista sai.
        assert_eq!(c[3].2, "SELECT id, total FROM pedidos;");
        assert_eq!(c[4].1, "▎ Oi, tudo bem? Corrigimos o cupom que deixava o total negativo. Pode testar de novo na");
        assert!(c[4].2.starts_with("Oi, tudo bem? Corrigimos o cupom que deixava o total negativo. Pode testar de novo na página"));
        assert!(c[4].2.ends_with("\n\nQualquer coisa, me chame."));
    }

    #[test]
    fn a_moldura_cobre_o_trecho_inteiro() {
        let (t, tela) = (da_resposta(), tela());
        let a = &achar(&t, &tela)[2];
        assert!(tela[a.primeira].contains("export function"));
        assert_eq!(tela[a.ultima].trim(), "}");
        assert!(a.ultima - a.primeira == 7);
    }

    /// A tela cheia do Claude Code: o seu pedido preso no alto, o trecho que
    /// começou acima e o que continua abaixo (com um aviso por cima).
    #[test]
    fn trecho_cortado_pela_tela_copia_inteiro() {
        let t = da_resposta();
        let tudo = tela();
        let inicio = tudo.iter().position(|l| l.contains("--testPathPattern")).unwrap();
        let fim = tudo.iter().position(|l| l.contains("página do carrinho")).unwrap();
        let mut cortada = vec!["❯ Corrige o cupom".to_string(), String::new()];
        cortada.extend(tudo[inicio..fim].iter().cloned());
        cortada.push("  ▎ página do carrinho, por fav Jump to bottom (ctrl+end) ↓".into());
        let c = copias(&t, &cortada);
        assert_eq!(c.iter().map(|c| c.0).collect::<Vec<_>>(), [Tipo::Codigo, Tipo::Codigo, Tipo::Codigo, Tipo::Texto]);
        assert!(c[0].2.starts_with("cd ~/projetos"));
        assert!(c[3].2.ends_with("me chame."));
    }

    #[test]
    fn o_que_so_parece_o_trecho_fica_de_fora() {
        let t = trechos(&[fala("agente", "```\nnpm test\nnpm run build\n```")]);
        let linhas = |l: &[&str]| l.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        // Só o começo de um bloco curto, ou o comando que você digitou.
        assert!(achar(&t, &linhas(&["● Bash(npm test)", "  npm test", "  passou"])).is_empty());
        assert!(achar(&t, &linhas(&["❯ npm test", "  npm run build"])).is_empty());
        assert_eq!(achar(&t, &linhas(&["", "  npm test", "  npm run build"])).len(), 1);
    }

    #[test]
    fn so_a_ultima_fala_da_vez_e_a_resposta() {
        let conversa = [
            fala("voce", "oi"),
            fala("agente", "Vou olhar."),
            fala("ferramenta", ""),
            fala("agente", "Achei."),
            fala("voce", "e agora?"),
            fala("agente", "Pronto."),
        ];
        let respostas: Vec<String> = trechos(&conversa).into_iter().map(|t| t.texto).collect();
        assert_eq!(respostas, ["Achei.", "Pronto."]);
    }

    #[test]
    fn cerca_maior_guarda_a_menor() {
        let t = da_mensagem("````md\n```sh\nls\n```\n````\n\n~~~\nsem fim");
        assert_eq!(t.iter().map(|t| (t.rotulo.as_str(), t.texto.as_str())).collect::<Vec<_>>(), [("md", "```sh\nls\n```"), ("código", "sem fim")]);
    }

    #[test]
    fn a_versao_formatada_leva_negrito_listas_e_tabelas() {
        let h = html("## Título\n\nUm **forte** e `a<b`.\n\n1. um\n   - dentro\n2. dois\n\n   ```\n   ls\n   ```\n\n| a | b |\n|---|---|\n| 1 | 2 |");
        assert_eq!(
            h,
            "<h2>Título</h2><p>Um <strong>forte</strong> e <code>a&lt;b</code>.</p><ol start=\"1\"><li>um</li><ul><li>dentro</li></ul><li>dois</li></ol><pre><code>ls</code></pre>\
             <table border=\"1\"><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>"
        );
    }
}
