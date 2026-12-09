//! As Páginas da tarefa, na aba Arquivos: os HTML que os agentes publicam
//! (publicar_pagina) para explicar algo, como a arquitetura do Archify. À
//! esquerda, a lista; no meio, a página desenhada pelo núcleo (num Chrome
//! sem janela, com a rede liberada e o disco fechado), com "Abrir no
//! navegador" e "Levar para a daily" (a página vira uma imagem da tarefa,
//! que aparece nos slides).

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, Align2, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2, vec2};

use crate::api;
use crate::gaveta::PedidoGaveta;
use crate::registro::{self, em_segundo_plano};
use crate::tema::{self, cores, forte};

const LINHA: f32 = 44.0;
/// A maior faixa de textura (a placa de vídeo não aceita lados enormes).
const FAIXA: usize = 2048;

/// O pedido que leva o agente da tarefa a gerar a arquitetura com o Archify.
pub const PEDIDO_ARCHIFY: &str = "Gere o diagrama de arquitetura deste projeto com o Archify (a skill archify, github.com/tt-a1i/archify; \
se não estiver instalada, me pergunte antes de instalar) e publique o HTML com a ferramenta publicar_pagina da Colmeia, título \"Arquitetura\".";

enum Estado<T> {
    Carregando,
    Pronto(T),
    Erro(String),
}

/// A página desenhada: as faixas de textura, de cima para baixo, e o
/// tamanho em pontos da tela.
struct Desenhada {
    faixas: Vec<(TextureHandle, egui::Vec2)>,
    tamanho: egui::Vec2,
    cortada: bool,
}

enum Resposta {
    Lista(Result<Vec<api::Pagina>, String>),
    Imagem(i64, Result<egui::ColorImage, String>, f32),
    Html(Result<String, String>),
    Daily(i64, Result<i64, String>),
    Removida(i64, Result<(), String>),
}

pub struct Paginas {
    tarefa: i64,
    lista: Estado<Vec<api::Pagina>>,
    aberta: Option<i64>,
    imagens: HashMap<i64, Estado<Desenhada>>,
    /// Levando para a daily (a página) e o recado do último pedido.
    levando: Option<i64>,
    recado: Option<(String, bool)>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

/// O dia (dd/mm) de um momento RFC 3339.
fn dia(momento: &str) -> String {
    match (momento.get(8..10), momento.get(5..7)) {
        (Some(d), Some(m)) => format!("{d}/{m}"),
        _ => String::new(),
    }
}

/// Corta a imagem em faixas de até FAIXA linhas.
fn em_faixas(img: egui::ColorImage) -> Vec<egui::ColorImage> {
    let [w, h] = img.size;
    if h <= FAIXA {
        return vec![img];
    }
    (0..h)
        .step_by(FAIXA)
        .map(|y| {
            let fim = (y + FAIXA).min(h);
            egui::ColorImage::new([w, fim - y], img.pixels[y * w..fim * w].to_vec())
        })
        .collect()
}

impl Paginas {
    pub fn nova(ctx: &egui::Context, tarefa: i64) -> Paginas {
        let mut p = Paginas { tarefa, lista: Estado::Carregando, aberta: None, imagens: HashMap::new(), levando: None, recado: None, canal: mpsc::channel() };
        p.pedir_lista(ctx);
        p
    }

    /// A lista pronta e a primeira página desenhada, para as fotos.
    #[cfg(test)]
    pub fn de_teste(ctx: &egui::Context, tarefa: i64, lista: Vec<api::Pagina>, png: &[u8]) -> Paginas {
        let aberta = lista.first().map(|p| p.id);
        let mut p = Paginas { tarefa, lista: Estado::Pronto(lista), aberta, imagens: HashMap::new(), levando: None, recado: None, canal: mpsc::channel() };
        if let Some(id) = aberta {
            let img = registro::decodificar(png, None).unwrap();
            p.guardar_imagem(ctx, id, img, 2.0);
        }
        p
    }

    pub fn quantas(&self) -> usize {
        match &self.lista {
            Estado::Pronto(l) => l.len(),
            _ => 0,
        }
    }

    pub fn pedir_lista(&mut self, ctx: &egui::Context) {
        let tarefa = self.tarefa;
        em_segundo_plano(&self.canal.0, ctx, move || Resposta::Lista(api::paginas(tarefa)));
    }

    fn guardar_imagem(&mut self, ctx: &egui::Context, id: i64, img: egui::ColorImage, escala: f32) {
        let tamanho = vec2(img.size[0] as f32, img.size[1] as f32) / escala;
        let cortada = tamanho.y >= 11999.0;
        let faixas = em_faixas(img)
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let t = vec2(f.size[0] as f32, f.size[1] as f32) / escala;
                (ctx.load_texture(format!("pagina-{id}-{i}"), f, egui::TextureOptions::LINEAR), t)
            })
            .collect();
        self.imagens.insert(id, Estado::Pronto(Desenhada { faixas, tamanho, cortada }));
    }

    fn receber(&mut self, ctx: &egui::Context) {
        while let Ok(r) = self.canal.1.try_recv() {
            match r {
                Resposta::Lista(Ok(l)) => {
                    // A aberta saiu (ou não havia): abre a mais nova.
                    if self.aberta.is_none_or(|id| !l.iter().any(|p| p.id == id)) {
                        self.aberta = l.first().map(|p| p.id);
                    }
                    // Uma página republicada com o mesmo título ganha id novo: a imagem velha sai.
                    self.imagens.retain(|id, _| l.iter().any(|p| p.id == *id));
                    self.lista = Estado::Pronto(l);
                }
                Resposta::Lista(Err(e)) => self.lista = Estado::Erro(e),
                Resposta::Imagem(id, Ok(img), escala) => self.guardar_imagem(ctx, id, img, escala),
                Resposta::Imagem(id, Err(e), _) => {
                    self.imagens.insert(id, Estado::Erro(e));
                }
                Resposta::Html(Ok(caminho)) => {
                    if let Err(e) = crate::sistema::abrir_pagina_gravada(&caminho) {
                        self.recado = Some((format!("Não consegui abrir no navegador: {e}"), true));
                    }
                }
                Resposta::Html(Err(e)) => self.recado = Some((e, true)),
                Resposta::Daily(id, r) => {
                    self.levando = None;
                    match r {
                        Ok(anexo) => {
                            if let Estado::Pronto(l) = &mut self.lista
                                && let Some(p) = l.iter_mut().find(|p| p.id == id)
                            {
                                p.anexo_id = anexo;
                            }
                            let texto = if anexo == 0 { "Saiu da daily." } else { "Está na daily: aparece no slide da tarefa, como uma seção." };
                            self.recado = Some((texto.into(), false));
                        }
                        Err(e) => self.recado = Some((e, true)),
                    }
                }
                Resposta::Removida(id, r) => match r {
                    Ok(()) => {
                        if let Estado::Pronto(l) = &mut self.lista {
                            l.retain(|p| p.id != id);
                            if self.aberta == Some(id) {
                                self.aberta = l.first().map(|p| p.id);
                            }
                        }
                        self.imagens.remove(&id);
                    }
                    Err(e) => self.recado = Some((e, true)),
                },
            }
        }
    }

    /// A coluna da esquerda: as páginas e, embaixo, o Archify.
    pub fn lista(&mut self, ui: &mut egui::Ui) -> Option<PedidoGaveta> {
        let p = cores();
        let ctx = ui.ctx().clone();
        self.receber(&ctx);
        let mut pedido = None;
        let altura_archify = 92.0;
        let area = Rect::from_min_max(ui.cursor().min, pos2(ui.max_rect().right(), ui.max_rect().bottom() - altura_archify - 8.0));
        match &self.lista {
            Estado::Carregando => {
                for i in 0..3 {
                    tema::esqueleto(
                        ui.painter(),
                        Rect::from_min_size(area.min + vec2(0.0, i as f32 * (LINHA + 6.0)), vec2(area.width(), LINHA)),
                        tema::RAIO_CONTROLE,
                    );
                }
            }
            Estado::Erro(e) => {
                ui.label(egui::RichText::new(e).size(12.5).color(p.erro));
            }
            Estado::Pronto(l) if l.is_empty() => {
                let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(4.0, 8.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                filho.label(egui::RichText::new("Nenhuma página ainda").size(14.0).strong().color(p.texto));
                filho.add_space(4.0);
                filho.label(
                    egui::RichText::new("Quando o agente explicar algo em HTML (um fluxo, uma arquitetura), ele publica aqui com publicar_pagina.")
                        .size(12.5)
                        .color(p.suave),
                );
            }
            Estado::Pronto(l) => {
                let mut abrir = None;
                let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
                egui::ScrollArea::vertical().id_salt(("paginas", self.tarefa)).auto_shrink(false).show(&mut filho, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for pg in l {
                        let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
                        let (rect, r) = ui.allocate_exact_size(vec2(largura, LINHA), Sense::click());
                        let escolhida = self.aberta == Some(pg.id);
                        if escolhida {
                            ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), tema::fundo_escolhido());
                        } else if r.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), p.realce);
                        }
                        // O ícone: uma folha com a faixa do topo, como uma página do navegador.
                        let icone = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(18.0, 22.0));
                        let cor = if escolhida { p.destaque } else { p.suave };
                        ui.painter().rect_stroke(icone, CornerRadius::same(3), Stroke::new(1.3, cor), StrokeKind::Inside);
                        ui.painter().rect_filled(Rect::from_min_size(icone.min, vec2(icone.width(), 5.0)), CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, cor);
                        for k in 0..3 {
                            let y = icone.top() + 9.5 + k as f32 * 3.5;
                            ui.painter().line_segment(
                                [pos2(icone.left() + 4.0, y), pos2(icone.right() - 4.0 - (k % 2) as f32 * 4.0, y)],
                                Stroke::new(1.0, cor.gamma_multiply(0.7)),
                            );
                        }
                        let x = rect.left() + 36.0;
                        let selo = if pg.anexo_id != 0 { 58.0 } else { 0.0 };
                        registro::texto_cortado(ui.painter(), pos2(x, rect.top() + 14.0), &pg.titulo, forte(13.0), p.texto, rect.right() - x - 8.0 - selo);
                        let meta = format!("{} · {}", dia(&pg.criado_em), registro::tamanho(pg.bytes as u64));
                        ui.painter().text(pos2(x, rect.top() + 31.0), Align2::LEFT_CENTER, meta, FontId::proportional(11.5), p.suave);
                        if pg.anexo_id != 0 {
                            tema::Pilula::neutra("na daily").pintar(ui.painter(), pos2(rect.right() - selo, rect.top() + 6.0));
                        }
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&pg.titulo).clicked() {
                            abrir = Some(pg.id);
                        }
                    }
                });
                if abrir.is_some() {
                    self.aberta = abrir;
                    self.recado = None;
                }
            }
        }
        // O Archify, no pé: pede ao agente da tarefa a arquitetura do projeto.
        let caixa = Rect::from_min_max(pos2(ui.max_rect().left(), ui.max_rect().bottom() - altura_archify), ui.max_rect().max);
        ui.painter().rect(caixa, CornerRadius::same(tema::RAIO_CARTAO), p.superficie_alta, Stroke::new(1.0, p.borda), StrokeKind::Inside);
        ui.painter().text(caixa.min + vec2(12.0, 12.0), Align2::LEFT_TOP, "Arquitetura do projeto", forte(13.0), p.texto);
        ui.painter().text(caixa.min + vec2(12.0, 31.0), Align2::LEFT_TOP, "O Archify desenha os módulos e as ligações.", FontId::proportional(12.0), p.suave);
        let mut filho = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(caixa.left_bottom() + vec2(12.0, -42.0), caixa.right_bottom() - vec2(12.0, 8.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if tema::botao_secundario(&mut filho, "Gerar com o Archify")
            .on_hover_text("Escreve o pedido para o agente da tarefa no Terminal; você revisa e envia")
            .clicked()
        {
            pedido = Some(PedidoGaveta::Citar(PEDIDO_ARCHIFY.into()));
        }
        pedido
    }

    /// O meio: a página aberta, com as ações no alto.
    pub fn meio(&mut self, ui: &mut egui::Ui) {
        let p = cores();
        let ctx = ui.ctx().clone();
        self.receber(&ctx);
        let Some(pg) = (match &self.lista {
            Estado::Pronto(l) => self.aberta.and_then(|id| l.iter().find(|p| p.id == id)).cloned(),
            _ => None,
        }) else {
            let r = ui.max_rect();
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "As páginas que os agentes publicam aparecem aqui.", FontId::proportional(13.5), p.suave);
            return;
        };
        // A faixa: o título à esquerda; Abrir no navegador, Levar para a daily e o menu à direita.
        let (faixa, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let mut barra =
            ui.new_child(egui::UiBuilder::new().id_salt(("pagina-faixa", pg.id)).max_rect(faixa).layout(egui::Layout::right_to_left(egui::Align::Center)));
        barra.spacing_mut().item_spacing.x = 6.0;
        let menu = tema::botao_icone(&mut barra, tema::Icone::Mais, 28.0).on_hover_text("Mais");
        egui::Popup::menu(&menu).show(|ui| {
            ui.set_min_width(200.0);
            if tema::opcao_menu_com(ui, "Remover a página", None, true) {
                let id = pg.id;
                em_segundo_plano(&self.canal.0, &ctx, move || Resposta::Removida(id, api::remover_pagina(id)));
                ui.close();
            }
        });
        let levando = self.levando == Some(pg.id);
        if pg.anexo_id != 0 {
            // Já está lá: clicar de novo tira.
            if tema::chip_alternar(&mut barra, if levando { "Tirando…" } else { "Na daily" }, true).on_hover_text("Clique para tirar da daily").clicked()
                && !levando
            {
                self.levando = Some(pg.id);
                self.recado = None;
                let id = pg.id;
                em_segundo_plano(&self.canal.0, &ctx, move || Resposta::Daily(id, api::tirar_pagina_da_daily(id).map(|_| 0)));
            }
        } else if tema::botao_principal(&mut barra, if levando { "Levando…" } else { "Levar para a daily" }, !levando)
            .on_hover_text("A página vira uma imagem da tarefa, no slide da daily e da sprint")
            .clicked()
        {
            self.levando = Some(pg.id);
            self.recado = None;
            let id = pg.id;
            em_segundo_plano(&self.canal.0, &ctx, move || Resposta::Daily(id, api::pagina_para_daily(id)));
        }
        if tema::botao_secundario(&mut barra, "Abrir no navegador").clicked() {
            let id = pg.id;
            em_segundo_plano(&self.canal.0, &ctx, move || Resposta::Html(gravar_para_abrir(id)));
        }
        let esquerda = Rect::from_min_max(faixa.min, pos2(barra.min_rect().left() - 12.0, faixa.max.y));
        registro::texto_cortado(ui.painter(), pos2(esquerda.left() + 2.0, esquerda.center().y), &pg.titulo, forte(15.0), p.texto, esquerda.width());
        if let Some((texto, erro)) = &self.recado {
            ui.add_space(2.0);
            ui.label(egui::RichText::new(texto).size(12.5).color(if *erro { p.erro } else { p.ok }));
        }
        ui.add_space(8.0);
        let corpo = Rect::from_min_max(ui.cursor().min, ui.max_rect().max);
        // A largura pedida é a da coluna; a página é desenhada uma vez nela.
        let largura = corpo.width().clamp(480.0, 1800.0);
        if let std::collections::hash_map::Entry::Vacant(v) = self.imagens.entry(pg.id) {
            v.insert(Estado::Carregando);
            let escala = ctx.pixels_per_point().clamp(1.0, 2.0);
            let id = pg.id;
            em_segundo_plano(&self.canal.0, &ctx, move || {
                Resposta::Imagem(id, api::imagem_da_pagina(id, largura as u32, escala).and_then(|png| registro::decodificar(&png, None)), escala)
            });
        }
        match self.imagens.get(&pg.id) {
            Some(Estado::Pronto(d)) => {
                let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(corpo).layout(egui::Layout::top_down(egui::Align::Center)));
                egui::ScrollArea::vertical().id_salt(("pagina", pg.id)).auto_shrink(false).show(&mut filho, |ui| {
                    let escala = (ui.available_width() / d.tamanho.x).min(1.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (t, tamanho) in &d.faixas {
                        ui.add(egui::Image::new(t).fit_to_exact_size(*tamanho * escala));
                    }
                    if d.cortada {
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("A página continua: abra no navegador para ver inteira.").size(12.5).color(p.suave));
                    }
                });
            }
            Some(Estado::Erro(e)) => {
                ui.painter().text(corpo.center(), Align2::CENTER_CENTER, e, FontId::proportional(13.5), p.erro);
            }
            _ => {
                tema::esqueleto(ui.painter(), corpo.shrink(4.0), tema::RAIO_CARTAO);
                ui.painter().text(corpo.center(), Align2::CENTER_CENTER, "Desenhando a página…", FontId::proportional(13.5), p.texto);
            }
        }
        ui.allocate_rect(corpo, Sense::hover());
    }
}

/// Grava o HTML num arquivo só do usuário (fora do repositório) para o
/// navegador do sistema abrir.
fn gravar_para_abrir(id: i64) -> Result<String, String> {
    let html = api::html_da_pagina(id)?;
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let pasta = base.join("colmeia-paginas");
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&pasta, std::fs::Permissions::from_mode(0o700));
    }
    let caminho = pasta.join(format!("pagina-{id}.html"));
    std::fs::write(&caminho, html).map_err(|e| e.to_string())?;
    Ok(caminho.to_string_lossy().into_owned())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn faixas_cortam_sem_perder_linha() {
        let img = egui::ColorImage::new([3, FAIXA * 2 + 5], vec![egui::Color32::RED; 3 * (FAIXA * 2 + 5)]);
        let f = em_faixas(img);
        assert_eq!(f.iter().map(|f| f.size[1]).collect::<Vec<_>>(), vec![FAIXA, FAIXA, 5]);
        assert_eq!(dia("2026-12-09T10:00:00Z"), "09/12");
    }
}
