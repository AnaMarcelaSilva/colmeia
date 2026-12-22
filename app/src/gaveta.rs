//! A árvore da pasta da tarefa (só leitura, um nível por pedido, em cache
//! por tarefa) e a pré-visualização de texto e imagem, com o número da
//! linha. A aba Arquivos da tarefa põe as duas nas colunas dela.
//!
//! Tudo é buscado no núcleo, que confina os caminhos à pasta da tarefa. A
//! gaveta só redesenha com entrada ou resposta: nada roda por tempo.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2, vec2};

use crate::api;
use crate::leitura;
use crate::registro;
use crate::tema::{self, cores, forte};

const ALTURA_LINHA: f32 = 24.0;
const ALTURA_LINHA_TEXTO: f32 = 18.0;

enum EstadoPasta {
    Carregando,
    Pronta(api::ListaArquivos),
    Erro(String),
}

enum EstadoPrevia {
    Carregando,
    Pronta { previa: api::Previa, linhas: Vec<String>, imagem: Option<Result<TextureHandle, String>> },
    Erro(String),
}

struct PreviaAberta {
    caminho: String,
    estado: EstadoPrevia,
    /// A linha pedida (a busca por texto): marcada e rolada até ela uma vez.
    linha: Option<usize>,
    rolar: bool,
    /// Markdown formatado em vez do código.
    ler: bool,
    /// A leitura montada, com a chave (largura, cores, letra) em que foi feita.
    lido: Option<leitura::Guardada>,
}

/// Um diagrama da leitura: desenhando no núcleo, pronto (a textura e o
/// tamanho em pixels da página) ou com o erro de quem desenhou.
enum EstadoDiagrama {
    Carregando,
    Pronto { textura: TextureHandle, tamanho: egui::Vec2 },
    Erro(String),
}

/// A chave de um diagrama: a língua, o texto e o tema em que foi desenhado.
fn chave_diagrama(lingua: &str, texto: &str, tema: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (lingua, texto, tema).hash(&mut h);
    h.finish()
}

enum Resposta {
    Diagrama(u64, Result<egui::ColorImage, String>),
    Lista(String, Result<api::ListaArquivos, String>),
    Previa(String, Result<api::Previa, String>),
    Imagem(String, Result<egui::ColorImage, String>),
}

/// O que a árvore e a pré-visualização pedem ao painel.
pub enum PedidoGaveta {
    /// Abrir a pasta (o caminho) no gerenciador de arquivos do sistema.
    AbrirPasta(String),
    /// O arquivo e, se houver, a linha.
    AbrirNoEditor(String, Option<usize>),
    AbrirNoSistema(String),
    Citar(String),
    /// Um endereço https (a página do PR no GitHub).
    AbrirLink(String),
}

/// O arquivo aberto, para o cabeçalho da aba: o caminho absoluto (vazio
/// até chegar), se veio cortado, a linha pedida, se é markdown e está
/// sendo lido formatado, e a linha de medidas ("3 linhas · 50 B").
#[derive(Clone, Debug)]
pub struct InfoPrevia {
    pub absoluto: String,
    pub cortado: bool,
    pub linha: Option<usize>,
    pub markdown: bool,
    pub ler: bool,
    /// É texto (o código e a leitura seguem o tema da leitura).
    pub texto: bool,
    pub meta: String,
}

/// Uma linha da árvore, já achatada na ordem em que aparece.
#[derive(Clone, Debug, PartialEq)]
pub enum Linha {
    Entrada { caminho: String, nivel: usize, entrada: api::Entrada, aberta: bool },
    Carregando { nivel: usize },
    Vazia { nivel: usize },
    Mais { nivel: usize },
    Erro { nivel: usize, texto: String },
}

/// A árvore de uma origem (a pasta de uma tarefa ou de um projeto), em
/// cache enquanto a tela roda.
pub struct Arvore {
    pub origem: api::Origem,
    pastas: HashMap<String, EstadoPasta>,
    abertas: HashSet<String>,
    cursor: Option<String>,
    /// A pasta que a árvore mostra como raiz ("" é a raiz do lugar): dois
    /// cliques numa pasta entram nela, e a migalha volta.
    vista: String,
    /// As vistas anteriores, para o "voltar".
    historico: Vec<String>,
    previa: Option<PreviaAberta>,
    /// O markdown abre formatado (a última escolha entre Ler e Código).
    ler_markdown: bool,
    /// Pedir o teclado para a gaveta (uma vez só).
    pub focar: bool,
    /// Os diagramas desenhados (ou desenhando), de todos os arquivos lidos.
    diagramas: HashMap<u64, EstadoDiagrama>,
    /// Quantos já chegaram: a leitura se refaz com a altura deles.
    diagramas_chegados: u64,
    /// O diagrama ampliado (clique nele), por cima da leitura.
    ampliado: Option<u64>,
    canal: (Sender<Resposta>, Receiver<Resposta>),
}

/// O ícone de um arquivo pelo nome: imagem, texto corrido, código ou o resto.
pub fn icone_do_arquivo(nome: &str) -> tema::Icone {
    let ext = nome.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => tema::Icone::Imagem,
        "md" | "txt" | "rst" | "adoc" | "pdf" | "doc" | "docx" => tema::Icone::Texto,
        "rs" | "go" | "ts" | "tsx" | "js" | "jsx" | "py" | "dart" | "java" | "kt" | "c" | "h" | "cpp" | "cs" | "rb" | "php" | "swift" | "sh" | "sql"
        | "css" | "scss" | "html" | "vue" | "svelte" => tema::Icone::Codigo,
        "json" | "yaml" | "yml" | "toml" | "xml" | "ini" | "env" | "lock" | "mod" | "sum" | "cfg" => tema::Icone::Esquema,
        _ => tema::Icone::Nota,
    }
}

fn juntar(pasta: &str, nome: &str) -> String {
    if pasta.is_empty() { nome.to_string() } else { format!("{pasta}/{nome}") }
}

fn pai(caminho: &str) -> Option<&str> {
    caminho.rsplit_once('/').map(|(p, _)| p).or(if caminho.is_empty() { None } else { Some("") })
}

impl Arvore {
    pub fn nova(ctx: &egui::Context, origem: api::Origem) -> Arvore {
        let mut a = Arvore {
            origem,
            pastas: HashMap::new(),
            abertas: HashSet::new(),
            cursor: None,
            vista: String::new(),
            historico: Vec::new(),
            diagramas: HashMap::new(),
            diagramas_chegados: 0,
            ampliado: None,
            previa: None,
            ler_markdown: true,
            focar: true,
            canal: mpsc::channel(),
        };
        a.pedir_pasta(ctx, String::new());
        a
    }

    /// A árvore com a raiz já lida, para as fotos (nada é pedido ao núcleo).
    #[cfg(test)]
    pub fn de_teste(origem: api::Origem, raiz: api::ListaArquivos) -> Arvore {
        let mut a = Arvore {
            origem,
            pastas: HashMap::new(),
            abertas: HashSet::new(),
            cursor: None,
            vista: String::new(),
            historico: Vec::new(),
            diagramas: HashMap::new(),
            diagramas_chegados: 0,
            ampliado: None,
            previa: None,
            ler_markdown: true,
            focar: false,
            canal: mpsc::channel(),
        };
        a.pastas.insert(String::new(), EstadoPasta::Pronta(raiz));
        a
    }

    /// Uma pasta já lida (e aberta, se `aberta`), para as fotos.
    #[cfg(test)]
    pub fn pasta_de_teste(&mut self, caminho: &str, lista: api::ListaArquivos, aberta: bool) {
        self.pastas.insert(caminho.to_string(), EstadoPasta::Pronta(lista));
        if aberta {
            self.abertas.insert(caminho.to_string());
        }
    }

    /// Um arquivo de texto já aberto, para as fotos.
    #[cfg(test)]
    pub fn previa_de_teste(&mut self, caminho: &str, texto: &str) {
        let previa = api::Previa {
            tipo: "texto".into(),
            caminho_absoluto: format!("/home/voce/projetos/loja-web/{caminho}"),
            bytes: texto.len() as u64,
            texto: texto.into(),
            linhas: texto.lines().count(),
            ..Default::default()
        };
        let linhas = texto.lines().map(str::to_string).collect();
        self.cursor = Some(caminho.to_string());
        self.previa = Some(PreviaAberta {
            caminho: caminho.into(),
            estado: EstadoPrevia::Pronta { previa, linhas, imagem: None },
            linha: None,
            rolar: false,
            ler: true,
            lido: None,
        });
    }

    /// Um diagrama já desenhado (o PNG do núcleo), para as fotos.
    #[cfg(test)]
    pub fn diagrama_de_teste(&mut self, ctx: &egui::Context, lingua: &str, texto: &str, png: &[u8]) {
        let img = registro::decodificar(png, None).unwrap();
        let tamanho = vec2(img.size[0] as f32, img.size[1] as f32) / 2.0;
        let textura = ctx.load_texture("diagrama-de-teste", img, egui::TextureOptions::LINEAR);
        self.diagramas.insert(chave_diagrama(lingua, texto, leitura::tema_dos_diagramas()), EstadoDiagrama::Pronto { textura, tamanho });
        self.diagramas_chegados += 1;
    }

    /// Escolhe a linha, como um clique, para as fotos.
    #[cfg(test)]
    pub fn escolher_de_teste(&mut self, caminho: &str) {
        self.cursor = Some(caminho.to_string());
    }

    fn pedir_pasta(&mut self, ctx: &egui::Context, caminho: String) {
        self.pastas.insert(caminho.clone(), EstadoPasta::Carregando);
        let origem = self.origem;
        registro::em_segundo_plano(&self.canal.0, ctx, move || {
            let r = api::arquivos(origem, &caminho);
            Resposta::Lista(caminho, r)
        });
    }

    /// "Atualizar": esquece o cache e busca de novo a raiz e as pastas abertas.
    pub fn atualizar(&mut self, ctx: &egui::Context) {
        self.pastas.clear();
        self.pedir_pasta(ctx, String::new());
        if !self.vista.is_empty() {
            self.pedir_pasta(ctx, self.vista.clone());
        }
        let abertas: Vec<String> = self.abertas.iter().cloned().collect();
        for p in abertas {
            self.pedir_pasta(ctx, p);
        }
    }

    fn alternar(&mut self, ctx: &egui::Context, caminho: &str) {
        if !self.abertas.remove(caminho) {
            self.abertas.insert(caminho.to_string());
            if !self.pastas.contains_key(caminho) {
                self.pedir_pasta(ctx, caminho.to_string());
            }
        }
    }

    /// A pasta mostrada como raiz da árvore ("" é a raiz do lugar).
    pub fn vista(&self) -> &str {
        &self.vista
    }

    pub fn pode_voltar(&self) -> bool {
        !self.historico.is_empty()
    }

    /// Mostra `caminho` como raiz da árvore (guarda a anterior para voltar).
    pub fn ir_para(&mut self, ctx: &egui::Context, caminho: &str) {
        if caminho == self.vista {
            return;
        }
        self.historico.push(std::mem::replace(&mut self.vista, caminho.to_string()));
        if !self.pastas.contains_key(caminho) {
            self.pedir_pasta(ctx, caminho.to_string());
        }
        self.cursor = None;
    }

    /// Sobe um nível; a pasta de onde se saiu fica escolhida.
    pub fn subir(&mut self, ctx: &egui::Context) {
        if self.vista.is_empty() {
            return;
        }
        let saiu = self.vista.clone();
        let acima = pai(&saiu).unwrap_or("").to_string();
        self.ir_para(ctx, &acima);
        self.cursor = Some(saiu);
    }

    /// Volta para a vista anterior; a de onde se saiu fica escolhida.
    pub fn voltar(&mut self, ctx: &egui::Context) {
        let Some(anterior) = self.historico.pop() else { return };
        let saiu = std::mem::replace(&mut self.vista, anterior);
        if !self.pastas.contains_key(&self.vista) {
            self.pedir_pasta(ctx, self.vista.clone());
        }
        self.cursor = Some(saiu);
    }

    pub fn abrir_previa(&mut self, ctx: &egui::Context, caminho: &str, mostrar: bool) {
        self.abrir_na_linha(ctx, caminho, None, mostrar);
    }

    /// Abre o arquivo e, com `linha`, marca e rola até ela.
    pub fn abrir_na_linha(&mut self, ctx: &egui::Context, caminho: &str, linha: Option<usize>, mostrar: bool) {
        self.cursor = Some(caminho.to_string());
        // Aberto numa linha (a busca): o código, que tem o número da linha.
        let ler = self.ler_markdown && linha.is_none();
        self.previa = Some(PreviaAberta { caminho: caminho.to_string(), estado: EstadoPrevia::Carregando, linha, rolar: linha.is_some(), ler, lido: None });
        let (origem, caminho) = (self.origem, caminho.to_string());
        registro::em_segundo_plano(&self.canal.0, ctx, move || {
            let r = api::ver_arquivo(origem, &caminho, mostrar);
            Resposta::Previa(caminho, r)
        });
    }

    fn receber(&mut self, ctx: &egui::Context) {
        while let Ok(r) = self.canal.1.try_recv() {
            match r {
                Resposta::Diagrama(chave, r) => {
                    let estado = match r {
                        Ok(img) => {
                            let tamanho = vec2(img.size[0] as f32, img.size[1] as f32) / 2.0;
                            EstadoDiagrama::Pronto { textura: ctx.load_texture(format!("diagrama-{chave}"), img, egui::TextureOptions::LINEAR), tamanho }
                        }
                        Err(e) => EstadoDiagrama::Erro(e),
                    };
                    self.diagramas.insert(chave, estado);
                    self.diagramas_chegados += 1;
                }
                Resposta::Lista(caminho, r) => {
                    let estado = match r {
                        Ok(l) => EstadoPasta::Pronta(l),
                        Err(e) => EstadoPasta::Erro(e),
                    };
                    self.pastas.insert(caminho, estado);
                }
                Resposta::Previa(caminho, r) => {
                    let Some(aberta) = self.previa.as_mut().filter(|p| p.caminho == caminho) else { continue };
                    aberta.estado = match r {
                        Ok(previa) => {
                            if previa.tipo == "imagem" {
                                let (origem, c) = (self.origem, caminho.clone());
                                registro::em_segundo_plano(&self.canal.0, ctx, move || {
                                    let img = api::imagem_do_arquivo(origem, &c).and_then(|png| registro::decodificar(&png, None));
                                    Resposta::Imagem(c, img)
                                });
                            }
                            let linhas = if previa.tipo == "texto" { previa.texto.lines().map(|l| l.replace('\t', "    ")).collect() } else { Vec::new() };
                            EstadoPrevia::Pronta { previa, linhas, imagem: None }
                        }
                        Err(e) => EstadoPrevia::Erro(e),
                    };
                }
                Resposta::Imagem(caminho, r) => {
                    if let Some(PreviaAberta { estado: EstadoPrevia::Pronta { imagem, .. }, .. }) = self.previa.as_mut().filter(|p| p.caminho == caminho) {
                        // Uma textura por arquivo aberto: sai junto com a pré-visualização.
                        *imagem = Some(r.map(|img| ctx.load_texture(format!("previa-{caminho}"), img, egui::TextureOptions::LINEAR)));
                    }
                }
            }
        }
    }

    /// As linhas que aparecem, na ordem: pastas abertas mostram o conteúdo
    /// (ou "carregando", "vazia", o erro e o aviso de lista cortada).
    pub fn linhas(&self) -> Vec<Linha> {
        let mut saida = Vec::new();
        self.achatar(&self.vista, 0, &mut saida);
        saida
    }

    fn achatar(&self, pasta: &str, nivel: usize, saida: &mut Vec<Linha>) {
        match self.pastas.get(pasta) {
            None | Some(EstadoPasta::Carregando) => saida.push(Linha::Carregando { nivel }),
            Some(EstadoPasta::Erro(e)) => saida.push(Linha::Erro { nivel, texto: e.clone() }),
            Some(EstadoPasta::Pronta(lista)) => {
                if lista.entradas.is_empty() {
                    saida.push(Linha::Vazia { nivel });
                }
                for e in &lista.entradas {
                    // A pasta .git na raiz não é para ler: só ocupa a primeira linha.
                    if pasta.is_empty() && e.pasta && e.nome == ".git" {
                        continue;
                    }
                    let caminho = juntar(pasta, &e.nome);
                    let aberta = e.pasta && !e.ignorada && !e.link && self.abertas.contains(&caminho);
                    saida.push(Linha::Entrada { caminho: caminho.clone(), nivel, entrada: e.clone(), aberta });
                    if aberta {
                        self.achatar(&caminho, nivel + 1, saida);
                    }
                }
                if lista.mais {
                    saida.push(Linha::Mais { nivel });
                }
            }
        }
    }

    /// O arquivo aberto na pré-visualização, se houver.
    /// A raiz, se já foi lida.
    pub fn raiz(&self) -> Option<&api::ListaArquivos> {
        match self.pastas.get("") {
            Some(EstadoPasta::Pronta(l)) => Some(l),
            _ => None,
        }
    }

    pub fn aberto(&self) -> Option<&str> {
        self.previa.as_ref().map(|p| p.caminho.as_str())
    }

    /// O teclado da árvore: ↑↓ andam, → abre, ← fecha (ou sobe), Enter
    /// pré-visualiza, Esc fecha a pré-visualização.
    fn teclado(&mut self, ctx: &egui::Context, linhas: &[Linha]) {
        let tecla = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if tecla(Key::Escape) {
            self.previa = None;
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
            self.voltar(ctx);
            return;
        }
        if tecla(Key::Backspace) {
            self.subir(ctx);
            return;
        }
        let entradas: Vec<(&String, &api::Entrada, bool)> = linhas
            .iter()
            .filter_map(|l| match l {
                Linha::Entrada { caminho, entrada, aberta, .. } => Some((caminho, entrada, *aberta)),
                _ => None,
            })
            .collect();
        if entradas.is_empty() {
            return;
        }
        let atual = self.cursor.as_ref().and_then(|c| entradas.iter().position(|(cam, _, _)| *cam == c));
        if tecla(Key::ArrowDown) {
            let i = atual.map_or(0, |i| (i + 1).min(entradas.len() - 1));
            self.cursor = Some(entradas[i].0.clone());
        } else if tecla(Key::ArrowUp) {
            let i = atual.map_or(0, |i| i.saturating_sub(1));
            self.cursor = Some(entradas[i].0.clone());
        } else if let Some(i) = atual {
            let (caminho, entrada, aberta) = (entradas[i].0.clone(), entradas[i].1.clone(), entradas[i].2);
            let pasta = entrada.pasta && !entrada.ignorada && !entrada.link;
            if tecla(Key::ArrowRight) && pasta && !aberta {
                self.alternar(ctx, &caminho);
            } else if tecla(Key::ArrowLeft) {
                if aberta {
                    self.abertas.remove(&caminho);
                } else if let Some(p) = pai(&caminho).filter(|p| !p.is_empty()) {
                    self.cursor = Some(p.to_string());
                }
            } else if tecla(Key::Enter) {
                if pasta {
                    self.alternar(ctx, &caminho);
                } else if !entrada.pasta && !entrada.link {
                    self.abrir_previa(ctx, &caminho, false);
                }
            }
        }
    }

    /// A árvore na `ui` (a coluna da esquerda da aba Arquivos). `mudadas`
    /// marca os arquivos que mudaram contra a branch base.
    pub fn mostrar_arvore(&mut self, ui: &mut egui::Ui, pasta: &str, mudadas: &HashMap<String, api::Mudanca>) -> Option<PedidoGaveta> {
        let ctx = ui.ctx().clone();
        self.receber(&ctx);
        let linhas = self.linhas();
        let id_foco = Id::new(("gaveta-arquivos", self.origem));
        if ctx.memory(|m| m.has_focus(id_foco)) {
            let filtro = egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ctx.memory_mut(|m| m.set_focus_lock_filter(id_foco, filtro));
            self.teclado(&ctx, &linhas);
        }
        // O foco da árvore: um retângulo que pega o teclado (uma vez só).
        let foco = ui.interact(ui.max_rect(), id_foco, Sense::focusable_noninteractive());
        if std::mem::take(&mut self.focar) {
            foco.request_focus();
        }
        self.coluna_arvore(ui, &linhas, pasta, id_foco, mudadas)
    }

    /// O conteúdo do arquivo aberto em `corpo` (a coluna do meio); o
    /// cabeçalho com o nome, os controles e as ações é de quem chama.
    pub fn mostrar_previa(&mut self, ui: &mut egui::Ui, corpo: Rect) {
        let ctx = ui.ctx().clone();
        self.receber(&ctx);
        self.coluna_previa(ui, corpo);
    }

    /// O que o cabeçalho precisa saber do arquivo aberto.
    pub fn info_da_previa(&self) -> Option<InfoPrevia> {
        let a = self.previa.as_ref()?;
        let (absoluto, cortado, meta, texto) = match &a.estado {
            EstadoPrevia::Pronta { previa, .. } => {
                let meta = match previa.tipo.as_str() {
                    "texto" => format!("{} {} · {}", previa.linhas, if previa.linhas == 1 { "linha" } else { "linhas" }, registro::tamanho(previa.bytes)),
                    "imagem" => format!("{} × {} · {}", previa.largura, previa.altura, previa.formato),
                    _ => registro::tamanho(previa.bytes),
                };
                (previa.caminho_absoluto.clone(), previa.cortado, meta, previa.tipo == "texto")
            }
            _ => (String::new(), false, String::new(), false),
        };
        Some(InfoPrevia { absoluto, cortado, linha: a.linha, markdown: texto && markdown_pelo_nome(&a.caminho), ler: a.ler, texto, meta })
    }

    /// Markdown: ler formatado (`true`) ou ver o código.
    pub fn ler_markdown(&mut self, ler: bool) {
        self.ler_markdown = ler;
        if let Some(a) = self.previa.as_mut() {
            a.ler = ler;
        }
    }

    pub fn fechar_previa(&mut self) {
        self.previa = None;
    }

    fn coluna_arvore(
        &mut self,
        ui: &mut egui::Ui,
        linhas: &[Linha],
        pasta: &str,
        id_foco: Id,
        mudadas: &HashMap<String, api::Mudanca>,
    ) -> Option<PedidoGaveta> {
        let ctx = ui.ctx().clone();
        let mut pedido = None;
        let topo = ui.cursor().top();
        let saida = tema::linhas_coladas(
            ui,
            egui::ScrollArea::vertical().id_salt(("arvore", self.origem)).auto_shrink(false),
            ALTURA_LINHA,
            linhas.len(),
            |ui, faixa| {
                for linha in &linhas[faixa] {
                    if let Some(pg) = self.linha(ui, linha, &ctx, id_foco, mudadas, pasta) {
                        pedido = Some(pg);
                    }
                }
            },
        );
        let area = Rect::from_min_max(pos2(saida.inner_rect.left(), topo), saida.inner_rect.right_bottom());
        registro::sombra_rolagem(ui.painter(), area, saida.state.offset.y);
        pedido
    }

    fn linha(
        &mut self,
        ui: &mut egui::Ui,
        linha: &Linha,
        ctx: &egui::Context,
        id_foco: Id,
        mudadas: &HashMap<String, api::Mudanca>,
        pasta: &str,
    ) -> Option<PedidoGaveta> {
        let p = cores();
        let largura = ui.available_width() - registro::MARGEM_ROLAGEM;
        let (rect, _) = ui.allocate_exact_size(vec2(largura, ALTURA_LINHA), Sense::hover());
        let pintor = ui.painter().clone();
        let recuo = |nivel: usize| rect.left() + 10.0 + nivel as f32 * 16.0;
        let erro_bloco = |texto: &str, nivel: usize| {
            let r = Rect::from_min_max(pos2(recuo(nivel), rect.top() + 1.0), pos2(rect.right() - 4.0, rect.bottom() - 1.0));
            pintor.rect_filled(r, CornerRadius::same(tema::RAIO_CONTROLE), tema::fundo_tingido(p, p.erro, tema::claro()));
            pintor.circle_filled(pos2(r.left() + 10.0, r.center().y), 3.5, p.erro);
            registro::texto_cortado(&pintor, pos2(r.left() + 20.0, r.center().y), texto, FontId::proportional(13.0), p.texto, r.width() - 24.0);
        };
        match linha {
            Linha::Carregando { nivel } => {
                tema::esqueleto(&pintor, Rect::from_min_size(pos2(recuo(*nivel) + 16.0, rect.center().y - 5.0), vec2(120.0, 10.0)), tema::RAIO_ETIQUETA);
                None
            }
            Linha::Vazia { nivel } => {
                let formato = egui::TextFormat { font_id: FontId::proportional(12.5), color: p.suave, italics: true, ..Default::default() };
                let g = pintor.layout_job(egui::text::LayoutJob::single_section("Pasta vazia".into(), formato));
                pintor.galley(pos2(recuo(*nivel) + 16.0, rect.center().y - g.size().y / 2.0), g, p.suave);
                None
            }
            Linha::Erro { nivel, texto } => {
                erro_bloco(texto, *nivel);
                None
            }
            Linha::Mais { nivel } => {
                let g = pintor.layout_no_wrap(format!("Mostrando {} itens · ", "2.000"), FontId::proportional(12.5), p.suave);
                let x = recuo(*nivel) + 16.0;
                let w = g.size().x;
                pintor.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, p.suave);
                let g = pintor.layout_no_wrap("Abrir pasta para ver todos".into(), FontId::proportional(12.5), p.destaque);
                let link = Rect::from_min_size(pos2(x + w, rect.center().y - g.size().y / 2.0), g.size());
                pintor.galley(link.min, g, p.destaque);
                let r = ui.interact(link, Id::new(("mais-arquivos", self.origem, *nivel)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                r.clicked().then_some(PedidoGaveta::AbrirPasta(pasta.to_string()))
            }
            Linha::Entrada { caminho, nivel, entrada, aberta } => {
                let x = recuo(*nivel);
                let pasta_que_abre = entrada.pasta && !entrada.ignorada && !entrada.link;
                let sentido = if entrada.ignorada { Sense::hover() } else { Sense::click() };
                let resposta = ui.interact(rect, Id::new(("linha-arquivo", self.origem, caminho.as_str())), sentido);
                let escolhida = self.cursor.as_deref() == Some(caminho.as_str()) || self.previa.as_ref().is_some_and(|pv| pv.caminho == *caminho);
                // Como num editor: a escolhida é uma faixa na largura toda,
                // o mouse só um realce leve.
                if escolhida {
                    pintor.rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), tema::fundo_escolhido());
                } else if resposta.hovered() && !entrada.ignorada {
                    pintor.rect_filled(rect, CornerRadius::same(tema::RAIO_ETIQUETA), p.realce.gamma_multiply(0.6));
                }
                let realcada = escolhida || (resposta.hovered() && !entrada.ignorada);
                // As guias de recuo, como num editor: um fio por nível aberto.
                for k in 0..*nivel {
                    let gx = recuo(k) + 8.0;
                    pintor.vline(gx, rect.y_range(), Stroke::new(1.0, p.borda.gamma_multiply(0.55)));
                }
                // O ícone do que é, como no Zed: a pasta aberta ou fechada
                // (sem a setinha) e o arquivo com a cor apagada do tipo.
                icone_da_entrada(&pintor, pos2(x + 8.0, rect.center().y), &entrada.nome, entrada.pasta, *aberta, entrada.ignorada);
                let fonte = FontId::proportional(13.0);
                let cor_nome = if entrada.ignorada {
                    p.suave
                } else if escolhida {
                    p.texto
                } else {
                    tema::misturar(p.texto, p.suave, 0.22)
                };
                // O que mudou na branch: a letra no lugar do tamanho (A novo, M
                // mudou); a pasta com algo mudado dentro ganha um ponto.
                let mudanca = mudadas.get(caminho.as_str());
                let mudou_dentro = entrada.pasta && mudanca.is_none() && {
                    let prefixo = format!("{caminho}/");
                    mudadas.keys().any(|k| k.starts_with(&prefixo))
                };
                // À direita, só a letra do que mudou (A novo, M mudou, D
                // apagado); o tamanho fica na dica, como num editor.
                let (tamanho, cor_tamanho) = match mudanca {
                    Some(m) => (m.estado.clone(), cor_da_mudanca(&m.estado)),
                    None => (String::new(), p.suave),
                };
                let g_tam = pintor.layout_no_wrap(tamanho, forte(11.5), cor_tamanho);
                if mudou_dentro {
                    pintor.circle_filled(pos2(rect.right() - 12.0, rect.center().y), 3.0, p.alerta);
                }
                let x_nome = x + 22.0;
                let largura_nome = rect.right() - x_nome - g_tam.size().x - 12.0 - if entrada.link { 16.0 } else { 0.0 };
                let g = tema::cortar(&pintor, &entrada.nome, egui::TextFormat::simple(fonte, cor_nome), largura_nome.max(20.0), 1, true);
                let fim_nome = x_nome + g.size().x;
                pintor.galley(pos2(x_nome, rect.center().y - g.size().y / 2.0), g, cor_nome);
                let _ = realcada;
                if entrada.link {
                    tema::externo(&pintor, pos2(fim_nome + 6.0 + 5.0, rect.center().y), p.suave);
                }
                pintor.galley(pos2(rect.right() - 8.0 - g_tam.size().x, rect.center().y - g_tam.size().y / 2.0), g_tam, cor_tamanho);
                let resposta = if entrada.ignorada {
                    resposta.on_hover_text("Não listada para não pesar")
                } else if entrada.link {
                    resposta.on_hover_text("Link: não é seguido")
                } else if entrada.pasta {
                    resposta.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Dois cliques entram na pasta")
                } else {
                    resposta.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{caminho} · {}", registro::tamanho(entrada.bytes)))
                };
                if resposta.double_clicked() && pasta_que_abre {
                    // Dois cliques: a pasta vira a raiz da árvore (o
                    // primeiro clique abriu, o segundo fechou; tanto faz).
                    self.ir_para(ctx, caminho);
                    ctx.memory_mut(|m| m.request_focus(id_foco));
                } else if resposta.clicked() {
                    self.cursor = Some(caminho.clone());
                    ctx.memory_mut(|m| m.request_focus(id_foco));
                    if pasta_que_abre {
                        self.alternar(ctx, caminho);
                    } else if !entrada.pasta && !entrada.link {
                        self.abrir_previa(ctx, caminho, false);
                    }
                }
                None
            }
        }
    }

    /// O markdown aberto, formatado na `largura`; refeito só quando ela ou o
    /// tema mudam. None quando não é markdown ou está no código.
    fn leitura(&mut self, pintor: &egui::Painter, largura_corpo: f32) -> Option<Arc<leitura::Documento>> {
        let tema = leitura::tema_dos_diagramas();
        let Arvore { previa, diagramas, diagramas_chegados, canal, .. } = self;
        let aberta = previa.as_mut().filter(|a| a.ler && markdown_pelo_nome(&a.caminho))?;
        let EstadoPrevia::Pronta { previa, .. } = &aberta.estado else { return None };
        if previa.tipo != "texto" {
            return None;
        }
        let largura = leitura::largura_do_texto(largura_corpo);
        let chave = leitura::chave(largura, *diagramas_chegados);
        if let Some((k, d)) = &aberta.lido
            && *k == chave
        {
            return Some(d.clone());
        }
        let tamanho = |lingua: &str, texto: &str| match diagramas.get(&chave_diagrama(lingua, texto, tema)) {
            Some(EstadoDiagrama::Pronto { tamanho, .. }) => Some(*tamanho),
            Some(EstadoDiagrama::Erro(_)) => Some(vec2(largura, 120.0)),
            _ => None,
        };
        let lingua = leitura::diagrama_pelo_nome(&aberta.caminho);
        let d = Arc::new(if lingua.is_empty() {
            leitura::montar(pintor, &previa.texto, largura, &tamanho)
        } else {
            leitura::montar_diagrama(lingua, &previa.texto, largura, &tamanho)
        });
        // Os diagramas que ainda não foram pedidos: o núcleo desenha, um por vez na thread.
        for dg in &d.diagramas {
            let k = chave_diagrama(&dg.lingua, &dg.texto, tema);
            if diagramas.contains_key(&k) {
                continue;
            }
            diagramas.insert(k, EstadoDiagrama::Carregando);
            let (lingua, texto, ctx) = (dg.lingua.clone(), dg.texto.clone(), pintor.ctx().clone());
            let largura_pedida = largura as u32;
            registro::em_segundo_plano(&canal.0, &ctx, move || {
                let img = api::desenhar_diagrama(&lingua, &texto, tema, largura_pedida).and_then(|png| registro::decodificar(&png, None));
                Resposta::Diagrama(k, img)
            });
        }
        aberta.lido = Some((chave, d.clone()));
        Some(d)
    }

    fn coluna_previa(&mut self, ui: &mut egui::Ui, corpo: Rect) {
        let p = cores();
        let ctx = ui.ctx().clone();
        // Rola até a linha pedida uma vez, quando o texto chega.
        let rolar = self.previa.as_mut().is_some_and(|p| matches!(p.estado, EstadoPrevia::Pronta { .. }) && std::mem::take(&mut p.rolar));
        let lido = self.leitura(ui.painter(), corpo.width());
        let Some(aberta) = &self.previa else { return };
        let aberta_linha = aberta.linha;
        let caminho = aberta.caminho.clone();
        let mut mostrar_mesmo_assim = false;
        let mut ampliar = None;
        match &aberta.estado {
            EstadoPrevia::Carregando => tema::esqueleto(ui.painter(), corpo.shrink(12.0), tema::RAIO_CONTROLE),
            EstadoPrevia::Erro(e) => {
                let r = Rect::from_min_size(corpo.min + vec2(12.0, 12.0), vec2(corpo.width() - 24.0, 36.0));
                ui.painter().rect_filled(r, CornerRadius::same(tema::RAIO_CONTROLE), tema::fundo_tingido(p, p.erro, tema::claro()));
                ui.painter().circle_filled(pos2(r.left() + 12.0, r.center().y), 3.5, p.erro);
                registro::texto_cortado(ui.painter(), pos2(r.left() + 24.0, r.center().y), e, FontId::proportional(13.0), p.texto, r.width() - 28.0);
            }
            EstadoPrevia::Pronta { previa, linhas, imagem } => match previa.tipo.as_str() {
                "texto" => match &lido {
                    Some(d) => {
                        if let Some(k) = ler(ui, corpo, d, previa.cortado, &caminho, &self.diagramas) {
                            ampliar = Some(k);
                        }
                    }
                    None => texto(ui, corpo, linhas, previa.cortado, &caminho, aberta_linha, rolar),
                },
                "imagem" => {
                    ui.painter().rect_filled(corpo, raio_do_corpo(), p.superficie);
                    match imagem {
                        Some(Ok(t)) => {
                            let tamanho = t.size_vec2();
                            let escala = ((corpo.width() - 32.0) / tamanho.x).min((corpo.height() - 32.0) / tamanho.y).min(1.0);
                            let caixa = Rect::from_center_size(corpo.center(), tamanho * escala);
                            egui::Image::new(t).corner_radius(CornerRadius::same(tema::RAIO_CONTROLE)).paint_at(ui, caixa);
                            ui.painter().rect_stroke(caixa, CornerRadius::same(tema::RAIO_CONTROLE), Stroke::new(1.0, p.borda), StrokeKind::Inside);
                        }
                        Some(Err(e)) => {
                            ui.painter().text(
                                corpo.center(),
                                Align2::CENTER_CENTER,
                                format!("Não consegui mostrar a imagem: {e}"),
                                FontId::proportional(13.0),
                                p.texto,
                            );
                        }
                        None => tema::esqueleto(ui.painter(), corpo.shrink(16.0), tema::RAIO_CONTROLE),
                    }
                }
                "sensivel" => {
                    let c = corpo.center();
                    let pintor = ui.painter();
                    pintor.circle_stroke(c - vec2(0.0, 44.0), 4.25, Stroke::new(1.5, p.alerta));
                    pintor.text(c - vec2(0.0, 22.0), Align2::CENTER_CENTER, "Este arquivo pode ter senhas ou chaves", forte(14.0), p.texto);
                    pintor.text(c, Align2::CENTER_CENTER, "A tela pode estar compartilhada.", FontId::proportional(13.0), p.suave);
                    let largura = ui.painter().layout_no_wrap("Mostrar mesmo assim".into(), FontId::proportional(13.0), p.texto).size().x + 28.0;
                    let r = Rect::from_center_size(c + vec2(0.0, 40.0), vec2(largura, 32.0));
                    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(r));
                    mostrar_mesmo_assim = tema::botao_secundario(&mut filho, "Mostrar mesmo assim").clicked();
                }
                _ => {
                    let c = corpo.center();
                    ui.painter().rect_filled(corpo, raio_do_corpo(), p.superficie);
                    ui.painter().text(c - vec2(0.0, 10.0), Align2::CENTER_CENTER, "Arquivo binário", forte(14.0), p.texto);
                    let texto = format!("{}, sem pré-visualização", registro::tamanho(previa.bytes));
                    ui.painter().text(c + vec2(0.0, 12.0), Align2::CENTER_CENTER, texto, FontId::proportional(13.0), p.suave);
                }
            },
        }
        if mostrar_mesmo_assim {
            self.abrir_previa(&ctx, &caminho, true);
        }
        if ampliar.is_some() {
            self.ampliado = ampliar;
        }
        self.diagrama_ampliado(&ctx);
    }

    /// O diagrama ampliado, por cima de tudo: do tamanho dele (ou do que
    /// cabe na janela), com rolagem; Esc ou clicar fora fecha.
    fn diagrama_ampliado(&mut self, ctx: &egui::Context) {
        let Some(k) = self.ampliado else { return };
        let Some(EstadoDiagrama::Pronto { textura, tamanho }) = self.diagramas.get(&k) else {
            self.ampliado = None;
            return;
        };
        let tela = ctx.content_rect();
        let maximo = tela.size() - vec2(96.0, 96.0);
        // No mínimo o tamanho natural; pequeno, ganha um pouco de zoom.
        let escala = (maximo.x / tamanho.x).min(maximo.y / tamanho.y).clamp(0.5, 1.6);
        let tamanho = *tamanho * escala;
        let textura = textura.clone();
        let modal = egui::Modal::new(Id::new("diagrama-ampliado")).frame(egui::Frame::NONE).show(ctx, |ui| {
            egui::ScrollArea::both().max_width(maximo.x).max_height(maximo.y).show(ui, |ui| {
                ui.add(egui::Image::new(&textura).fit_to_exact_size(tamanho).corner_radius(CornerRadius::same(14)));
            });
        });
        if modal.should_close() {
            self.ampliado = None;
        }
    }
}

/// A cor apagada de cada tipo de arquivo (no tema claro, mais escura para
/// ler no fundo branco). None: o cinza do texto suave.
fn cor_do_tipo(nome: &str) -> Option<Color32> {
    let minusculo = nome.to_ascii_lowercase();
    let ext = minusculo.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let hex = match ext {
        _ if minusculo.starts_with(".git") => 0xd56b52,
        "md" | "markdown" | "txt" | "rst" | "adoc" => 0x8f9bb3,
        "mmd" | "mermaid" => 0xc58ad6,
        "puml" | "plantuml" | "pu" => 0xd6a05a,
        "drawio" | "dio" => 0xe0884a,
        "json" | "yaml" | "yml" | "toml" | "xml" | "ini" | "cfg" | "env" => 0xcbb35a,
        "ts" | "tsx" => 0x5f93d6,
        "js" | "jsx" | "mjs" | "cjs" => 0xd6c35a,
        "rs" => 0xd58a5a,
        "go" | "mod" | "sum" => 0x5fb3c9,
        "py" => 0x6f9ed6,
        "dart" => 0x5fa8d6,
        "java" | "kt" | "kts" | "gradle" => 0xd67a5a,
        "sh" | "bash" | "zsh" | "ps1" | "bat" => 0x8fbf6f,
        "sql" => 0xc9a35f,
        "css" | "scss" | "less" => 0x6f8fe0,
        "html" | "htm" | "vue" | "svelte" => 0xe07a5a,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => 0x5fb39b,
        _ => return None,
    };
    let c = Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    Some(if tema::claro() { tema::misturar(c, cores().texto, 0.3) } else { c })
}

/// O ícone de uma linha da árvore: a pasta (aberta ou fechada) ou o
/// arquivo, desenhado pelo tipo e na cor dele.
pub fn icone_da_entrada(pintor: &egui::Painter, c: egui::Pos2, nome: &str, pasta: bool, aberta: bool, apagado: bool) {
    let p = cores();
    let mut cor = if pasta { p.suave } else { cor_do_tipo(nome).unwrap_or(p.suave) };
    if apagado {
        cor = cor.gamma_multiply(0.55);
    }
    let traco = Stroke::new(1.3, cor);
    let linha = |pts: Vec<egui::Pos2>| pintor.add(egui::Shape::line(pts, traco));
    if pasta {
        if aberta {
            linha(vec![c + vec2(-6.5, 5.0), c + vec2(-6.5, -4.5), c + vec2(-2.5, -4.5), c + vec2(-1.0, -3.0), c + vec2(4.5, -3.0), c + vec2(4.5, -1.0)]);
            linha(vec![c + vec2(-6.5, 5.0), c + vec2(-4.5, -0.5), c + vec2(7.0, -0.5), c + vec2(5.0, 5.0), c + vec2(-6.5, 5.0)]);
        } else {
            linha(vec![
                c + vec2(-6.5, -4.5),
                c + vec2(-2.5, -4.5),
                c + vec2(-1.0, -3.0),
                c + vec2(6.5, -3.0),
                c + vec2(6.5, 5.0),
                c + vec2(-6.5, 5.0),
                c + vec2(-6.5, -4.5),
            ]);
        }
        return;
    }
    let minusculo = nome.to_ascii_lowercase();
    let ext = minusculo.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let sigla = |texto: &str| {
        pintor.rect_stroke(Rect::from_center_size(c, vec2(13.0, 11.0)), CornerRadius::same(3), traco, StrokeKind::Middle);
        pintor.text(c + vec2(0.0, 0.5), Align2::CENTER_CENTER, texto, FontId::proportional(6.5), cor);
    };
    match ext {
        _ if minusculo.starts_with(".git") => {
            pintor.circle_stroke(c + vec2(-3.0, -4.0), 1.6, traco);
            pintor.circle_stroke(c + vec2(-3.0, 4.5), 1.6, traco);
            pintor.circle_stroke(c + vec2(3.5, -1.0), 1.6, traco);
            pintor.line_segment([c + vec2(-3.0, -2.4), c + vec2(-3.0, 2.9)], traco);
            linha(vec![c + vec2(3.5, 0.6), c + vec2(3.0, 2.0), c + vec2(-2.0, 2.6)]);
        }
        "md" | "markdown" | "txt" | "rst" | "adoc" => {
            for (y, l) in [(-4.0, 11.0), (-0.5, 11.0), (3.0, 11.0), (6.5, 7.0)] {
                pintor.line_segment([c + vec2(-5.5, y - 1.0), c + vec2(-5.5 + l, y - 1.0)], traco);
            }
        }
        "mmd" | "mermaid" | "puml" | "plantuml" | "pu" | "drawio" | "dio" => {
            // Duas caixas ligadas: um diagrama.
            pintor.rect_stroke(Rect::from_min_size(c + vec2(-6.5, -6.0), vec2(5.5, 4.5)), CornerRadius::same(1), traco, StrokeKind::Middle);
            pintor.rect_stroke(Rect::from_min_size(c + vec2(1.0, 1.5), vec2(5.5, 4.5)), CornerRadius::same(1), traco, StrokeKind::Middle);
            linha(vec![c + vec2(-3.75, -1.5), c + vec2(-3.75, 3.75), c + vec2(1.0, 3.75)]);
        }
        "json" | "yaml" | "yml" | "toml" | "xml" | "ini" | "cfg" | "env" | "lock" => {
            linha(vec![
                c + vec2(-2.0, -6.0),
                c + vec2(-4.0, -5.0),
                c + vec2(-4.0, -1.0),
                c + vec2(-6.0, 0.0),
                c + vec2(-4.0, 1.0),
                c + vec2(-4.0, 5.0),
                c + vec2(-2.0, 6.0),
            ]);
            linha(vec![
                c + vec2(2.0, -6.0),
                c + vec2(4.0, -5.0),
                c + vec2(4.0, -1.0),
                c + vec2(6.0, 0.0),
                c + vec2(4.0, 1.0),
                c + vec2(4.0, 5.0),
                c + vec2(2.0, 6.0),
            ]);
        }
        "ts" | "tsx" => sigla("TS"),
        "js" | "jsx" | "mjs" | "cjs" => sigla("JS"),
        "rs" => sigla("RS"),
        "go" => sigla("GO"),
        "py" => sigla("PY"),
        "sql" => {
            pintor.add(egui::Shape::ellipse_stroke(c + vec2(0.0, -4.0), vec2(5.5, 2.0), traco));
            pintor.line_segment([c + vec2(-5.5, -4.0), c + vec2(-5.5, 4.5)], traco);
            pintor.line_segment([c + vec2(5.5, -4.0), c + vec2(5.5, 4.5)], traco);
            pintor.add(egui::Shape::line(
                (0..=12)
                    .map(|i| {
                        let a = std::f32::consts::PI * i as f32 / 12.0;
                        c + vec2(5.5 * a.cos(), 4.5 + 2.0 * a.sin())
                    })
                    .collect(),
                traco,
            ));
        }
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" => tema::desenhar_icone(pintor, c, tema::Icone::Imagem, cor),
        "sh" | "bash" | "zsh" | "ps1" | "bat" => {
            linha(vec![c + vec2(-5.5, -3.5), c + vec2(-2.0, 0.0), c + vec2(-5.5, 3.5)]);
            pintor.line_segment([c + vec2(0.0, 4.0), c + vec2(5.5, 4.0)], traco);
        }
        _ => {
            let icone = icone_do_arquivo(nome);
            if matches!(icone, tema::Icone::Codigo) {
                linha(vec![c + vec2(-2.5, -5.0), c + vec2(-6.5, 0.0), c + vec2(-2.5, 5.0)]);
                linha(vec![c + vec2(2.5, -5.0), c + vec2(6.5, 0.0), c + vec2(2.5, 5.0)]);
            } else {
                // A folha com o canto dobrado.
                linha(vec![c + vec2(-4.5, -6.0), c + vec2(1.5, -6.0), c + vec2(5.0, -2.5), c + vec2(5.0, 6.0), c + vec2(-4.5, 6.0), c + vec2(-4.5, -6.0)]);
                linha(vec![c + vec2(1.5, -6.0), c + vec2(1.5, -2.5), c + vec2(5.0, -2.5)]);
            }
        }
    }
}

/// Se o arquivo se lê formatado: markdown ou um diagrama (.mmd, .puml, .drawio).
fn markdown_pelo_nome(caminho: &str) -> bool {
    let nome = caminho.rsplit('/').next().unwrap_or(caminho).to_ascii_lowercase();
    nome.ends_with(".md") || nome.ends_with(".markdown") || !leitura::diagrama_pelo_nome(&nome).is_empty()
}

/// O markdown lido: títulos, listas, caixas, tabelas e código formatados,
/// com rolagem. Links e imagens ficam como texto (nada abre a rede).
/// Os cantos do corpo do arquivo: os de baixo seguem a coluna.
fn raio_do_corpo() -> CornerRadius {
    CornerRadius { nw: 0, ne: 0, sw: tema::RAIO_SUPERFICIE - 2, se: tema::RAIO_SUPERFICIE - 2 }
}

/// O documento lido, com os diagramas no lugar. Devolve o diagrama clicado
/// (para ampliar).
fn ler(ui: &mut egui::Ui, corpo: Rect, d: &leitura::Documento, cortado: bool, caminho: &str, diagramas: &HashMap<u64, EstadoDiagrama>) -> Option<u64> {
    let faixa_corte = if cortado { 32.0 } else { 0.0 };
    let tema = leitura::tema_dos_diagramas();
    let mut clicado = None;
    let mut pintar = |ui: &mut egui::Ui, i: usize, rect: Rect| {
        let p = leitura::paleta();
        let dg = &d.diagramas[i];
        let k = chave_diagrama(&dg.lingua, &dg.texto, tema);
        let pintor = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect.expand(1.0)));
        match diagramas.get(&k) {
            Some(EstadoDiagrama::Pronto { textura, tamanho }) => {
                let escala = (rect.width() / tamanho.x).min(1.0);
                let caixa = Rect::from_min_size(pos2(rect.center().x - tamanho.x * escala / 2.0, rect.top()), *tamanho * escala);
                pintor.image(textura.id(), caixa, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                let r = ui
                    .interact(caixa, Id::new(("diagrama", caminho, i)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::ZoomIn)
                    .on_hover_text("Clique para ampliar");
                if r.clicked() {
                    clicado = Some(k);
                }
            }
            Some(EstadoDiagrama::Erro(e)) => {
                pintor.rect(
                    rect,
                    CornerRadius::same(tema::RAIO_CONTROLE),
                    leitura::fundo_do_bloco(p),
                    Stroke::new(1.0, p.erro.gamma_multiply(0.5)),
                    StrokeKind::Inside,
                );
                pintor.circle_filled(pos2(rect.left() + 18.0, rect.top() + 22.0), 3.5, p.erro);
                let g = pintor.layout(e.clone(), FontId::proportional(13.0), p.texto, rect.width() - 46.0);
                pintor.galley(pos2(rect.left() + 30.0, rect.top() + 14.0), g, p.texto);
                let codigo = pintor.layout(dg.texto.clone(), FontId::monospace(11.5), p.suave, rect.width() - 46.0);
                pintor.galley(pos2(rect.left() + 30.0, rect.top() + 48.0), codigo, p.suave);
            }
            _ => {
                // Desenhando: o código apagado por trás e o aviso por cima.
                pintor.rect_filled(rect, CornerRadius::same(tema::RAIO_CONTROLE), leitura::fundo_do_bloco(p));
                let g = pintor.layout(dg.texto.clone(), FontId::monospace(11.5), p.suave.gamma_multiply(0.45), rect.width() - 28.0);
                pintor.galley(rect.min + vec2(14.0, 14.0), g, p.suave);
                let nome = match dg.lingua.as_str() {
                    "plantuml" => "PlantUML",
                    "drawio" => "draw.io",
                    _ => "mermaid",
                };
                pintor.text(rect.center(), Align2::CENTER_CENTER, format!("Desenhando o diagrama {nome}…"), FontId::proportional(13.0), p.texto);
            }
        }
    };
    leitura::mostrar(ui, corpo, d, Id::new(("previa-ler", caminho)), raio_do_corpo(), faixa_corte, &mut pintar);
    if cortado {
        faixa_cortado(ui, corpo, faixa_corte);
    }
    clicado
}

/// O texto do arquivo: monoespaçado, com número de linha, sem quebra e só as
/// linhas visíveis desenhadas.
fn texto(ui: &mut egui::Ui, corpo: Rect, linhas: &[String], cortado: bool, caminho: &str, alvo: Option<usize>, rolar: bool) {
    // O código segue o tema e a letra da leitura (o "Aa" do cabeçalho).
    let p = leitura::paleta();
    let escala = leitura::letra() / leitura::LETRA_PADRAO as f32;
    let altura_linha = (ALTURA_LINHA_TEXTO * escala).round();
    // O fundo do editor de borda a borda, como num editor de código.
    ui.painter().rect_filled(corpo, raio_do_corpo(), p.terminal_fundo);
    let faixa_corte = if cortado { 32.0 } else { 0.0 };
    let area = Rect::from_min_max(corpo.min + vec2(0.0, 8.0), corpo.max - vec2(0.0, faixa_corte + 8.0));
    let digitos = linhas.len().max(1).to_string().len() as f32;
    let calha = digitos * 7.5 * escala + 16.0;
    let fonte = FontId::monospace(12.5 * escala);
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
    // Barras sólidas: a horizontal aparece sempre que uma linha passa da
    // largura (as flutuantes só surgiam com o mouse em cima, e parecia que a
    // linha longa não tinha fim). Shift+rodinha também anda para o lado.
    filho.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    let mut rolagem = egui::ScrollArea::both().id_salt(("previa-texto", caminho)).auto_shrink(false);
    if let Some(n) = alvo.filter(|_| rolar) {
        // A linha achada fica no terço de cima.
        rolagem = rolagem.vertical_scroll_offset((n.saturating_sub(1) as f32 * altura_linha - area.height() / 3.0).max(0.0));
    }
    tema::linhas_coladas(&mut filho, rolagem, altura_linha, linhas.len(), |ui, faixa| {
        for n in faixa {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(calha + 8.0), altura_linha), Sense::hover());
            if alvo == Some(n + 1) {
                ui.painter().rect_filled(r, CornerRadius::ZERO, p.alerta.gamma_multiply(0.16));
            }
            ui.painter().text(pos2(r.left() + calha - 8.0, r.center().y), Align2::RIGHT_CENTER, (n + 1).to_string(), fonte.clone(), p.suave);
            let g = ui.painter().layout_no_wrap(linhas[n].clone(), fonte.clone(), p.terminal_texto);
            let largura = g.size().x;
            ui.painter().galley(pos2(r.left() + calha, r.center().y - g.size().y / 2.0), g, p.terminal_texto);
            // Reserva a largura da linha para a rolagem horizontal.
            if largura + calha > r.width() {
                ui.allocate_exact_size(vec2(largura + calha, 0.0), Sense::hover());
            }
        }
    });
    if cortado {
        faixa_cortado(ui, corpo, faixa_corte);
    }
}

/// A faixa embaixo do arquivo que veio cortado.
fn faixa_cortado(ui: &egui::Ui, corpo: Rect, altura: f32) {
    let p = cores();
    let faixa = Rect::from_min_max(pos2(corpo.left(), corpo.bottom() - altura), corpo.max);
    ui.painter().rect_filled(faixa, raio_do_corpo(), p.superficie);
    let g = ui.painter().layout_no_wrap("Mostrando os primeiros 256 KB · abra no editor para ver tudo".into(), FontId::proportional(12.5), p.texto);
    ui.painter().galley(pos2(faixa.left() + 12.0, faixa.center().y - g.size().y / 2.0), g, Color32::WHITE);
}

/// A cor da letra da mudança: A novo, M mudou, D apagado.
pub fn cor_da_mudanca(estado: &str) -> Color32 {
    let p = cores();
    match estado {
        "A" => p.ok,
        "D" => p.erro,
        _ => p.alerta,
    }
}

/// Menor sobra ao lado da Colmeia que ainda serve para o navegador.
const SOBRA_MINIMA: f32 = 360.0;

/// A geometria da janela do navegador: à direita da Colmeia se sobrar pelo
/// menos 360 pontos; senão, na metade direita do monitor, começando abaixo
/// do cabeçalho da tarefa (`topo`, em pontos da tela), para os botões dele
/// continuarem à vista. Em pixels da tela (pontos × escala), nunca mais alta
/// que o monitor. Medidas absurdas são ignoradas: o X11 sem gerenciador de
/// janelas já informou um monitor de 1x1 (e a janela do navegador nascia
/// numa tirinha de 500x88 no canto). Sem monitor, a metade direita da
/// própria Colmeia, abaixo do cabeçalho.
pub fn geometria_ao_lado(janela: Option<Rect>, monitor: Option<egui::Vec2>, escala: f32, topo: Option<f32>) -> Option<[i32; 4]> {
    let px = |v: f32| (v * escala).round() as i32;
    let janela = janela.filter(|j| j.width() >= 200.0 && j.height() >= 200.0 && j.right() > 0.0);
    let Some(monitor) = monitor.filter(|m| m.x >= 640.0 && m.y >= 480.0) else {
        let j = janela?;
        let y = topo.unwrap_or(j.top()).clamp(j.top(), j.bottom() - 200.0);
        return Some([px(j.center().x), px(y), px(j.width() / 2.0), px(j.bottom() - y)]);
    };
    let janela = janela.filter(|j| j.left() < monitor.x);
    let metade = monitor.x / 2.0;
    if let Some(j) = janela {
        let sobra = monitor.x - j.right();
        if sobra >= SOBRA_MINIMA {
            let y = j.top().clamp(0.0, monitor.y - 300.0);
            return Some([px(j.right()), px(y), px(sobra), px(j.height().max(480.0).min(monitor.y - y))]);
        }
        // A Colmeia ocupa a metade direita: o navegador fica abaixo do cabeçalho.
        if let Some(t) = topo
            && j.right() > metade
        {
            let y = t.clamp(0.0, monitor.y - 300.0);
            return Some([px(metade), px(y), px(metade), px(monitor.y - y)]);
        }
    }
    Some([px(metade), 0, px(metade), px(monitor.y)])
}

/// O endereço como o usuário digitou vira um endereço aceito pelo núcleo:
/// "localhost:5173" vira http, um nome de site vira https e um caminho
/// absoluto vira file://. O núcleo continua conferindo.
pub fn normalizar_endereco(texto: &str) -> String {
    let t = texto.trim();
    if t.is_empty() || t.contains("://") {
        return t.to_string();
    }
    if t.starts_with('/') {
        return format!("file://{t}");
    }
    let host = t.split(['/', '?', '#']).next().unwrap_or(t);
    let nome = host.rsplit_once(':').map_or(host, |(h, porta)| if porta.chars().all(|c| c.is_ascii_digit()) { h } else { host });
    let local =
        nome == "localhost" || nome.ends_with(".localhost") || nome.split('.').all(|parte| !parte.is_empty() && parte.chars().all(|c| c.is_ascii_digit()));
    if local { format!("http://{t}") } else { format!("https://{t}") }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn entrada(nome: &str, pasta: bool) -> api::Entrada {
        api::Entrada { nome: nome.into(), pasta, ..Default::default() }
    }

    #[test]
    fn arvore_achata_so_as_pastas_abertas() {
        let mut a = Arvore {
            origem: api::Origem::Tarefa(1),
            pastas: HashMap::new(),
            abertas: HashSet::new(),
            cursor: None,
            vista: String::new(),
            historico: Vec::new(),
            diagramas: HashMap::new(),
            diagramas_chegados: 0,
            ampliado: None,
            previa: None,
            ler_markdown: true,
            focar: false,
            canal: mpsc::channel(),
        };
        assert_eq!(a.linhas(), vec![Linha::Carregando { nivel: 0 }]);
        let mut git = entrada(".git", true);
        git.ignorada = true;
        a.pastas.insert(
            String::new(),
            EstadoPasta::Pronta(api::ListaArquivos { entradas: vec![git, entrada("src", true), entrada("README.md", false)], mais: false }),
        );
        a.abertas.insert("src".into());
        a.abertas.insert(".git".into());
        let linhas = a.linhas();
        // A .git da raiz fica de fora; src aberta ainda carregando.
        assert_eq!(linhas.len(), 3);
        assert!(matches!(&linhas[0], Linha::Entrada { caminho, aberta: true, .. } if caminho == "src"));
        assert_eq!(linhas[1], Linha::Carregando { nivel: 1 });
        a.pastas.insert("src".into(), EstadoPasta::Pronta(api::ListaArquivos { entradas: vec![], mais: false }));
        assert_eq!(a.linhas()[1], Linha::Vazia { nivel: 1 });
        assert_eq!(pai("src/main.rs"), Some("src"));
        assert_eq!(pai("README.md"), Some(""));
        // Entrar em src: ela vira a raiz, sem recuo; voltar devolve a raiz.
        let ctx = egui::Context::default();
        a.ir_para(&ctx, "src");
        assert_eq!(a.linhas(), vec![Linha::Vazia { nivel: 0 }]);
        assert!(a.pode_voltar());
        a.voltar(&ctx);
        assert_eq!(a.vista(), "");
        assert_eq!(a.cursor.as_deref(), Some("src"));
    }

    #[test]
    fn markdown_pelo_final_do_nome() {
        assert!(markdown_pelo_nome("docs/LEIAME.md"));
        assert!(markdown_pelo_nome("notas.Markdown"));
        assert!(!markdown_pelo_nome("md/config.toml"));
        assert!(!markdown_pelo_nome("mdx"));
    }

    #[test]
    fn endereco_sem_esquema_ganha_um() {
        assert_eq!(normalizar_endereco("localhost:5173/pedidos"), "http://localhost:5173/pedidos");
        assert_eq!(normalizar_endereco("127.0.0.1:8080"), "http://127.0.0.1:8080");
        assert_eq!(normalizar_endereco("exemplo.com.br/a"), "https://exemplo.com.br/a");
        assert_eq!(normalizar_endereco("https://x.com"), "https://x.com");
        assert_eq!(normalizar_endereco(" /tmp/loja-web/index.html "), "file:///tmp/loja-web/index.html");
    }

    #[test]
    fn navegador_ao_lado_ou_na_metade_direita() {
        let monitor = Some(vec2(1920.0, 1080.0));
        let janela = |x: f32, y: f32, l: f32, a: f32| Some(Rect::from_min_size(pos2(x, y), vec2(l, a)));
        // Cabe à direita da janela.
        assert_eq!(geometria_ao_lado(janela(0.0, 0.0, 1200.0, 900.0), monitor, 1.0, None), Some([1200, 0, 720, 900]));
        // Sobra estreita, mas de pelo menos 360: usa a sobra.
        assert_eq!(geometria_ao_lado(janela(0.0, 0.0, 1240.0, 720.0), Some(vec2(1600.0, 900.0)), 1.0, Some(60.0)), Some([1240, 0, 360, 720]));
        // Janela maximizada sem cabeçalho de tarefa: a metade direita do monitor, por cima.
        assert_eq!(geometria_ao_lado(janela(0.0, 0.0, 1920.0, 1080.0), monitor, 1.0, None), Some([960, 0, 960, 1080]));
        // Com o cabeçalho da tarefa: abaixo dele, sem esconder os botões.
        assert_eq!(geometria_ao_lado(janela(0.0, 0.0, 1280.0, 720.0), Some(vec2(1600.0, 900.0)), 1.0, Some(96.0)), Some([800, 96, 800, 804]));
        // Nunca mais alta que o monitor.
        assert_eq!(geometria_ao_lado(janela(0.0, 200.0, 1000.0, 900.0), Some(vec2(1600.0, 900.0)), 1.0, None), Some([1000, 200, 600, 700]));
        // Tamanho absurdo (1 px de largura): como se não soubesse da janela.
        assert_eq!(geometria_ao_lado(janela(0.0, 0.0, 1.0, 88.0), Some(vec2(1600.0, 900.0)), 1.0, None), Some([800, 0, 800, 900]));
        assert_eq!(geometria_ao_lado(None, monitor, 2.0, None), Some([1920, 0, 1920, 2160]));
        assert_eq!(geometria_ao_lado(None, None, 1.0, None), None);
        assert_eq!(geometria_ao_lado(None, Some(vec2(1.0, 1.0)), 1.0, None), None);
        // Monitor de 1x1 (o X11 já mandou): a metade direita da Colmeia, abaixo do cabeçalho.
        assert_eq!(geometria_ao_lado(janela(0.0, 0.0, 1280.0, 720.0), Some(vec2(1.0, 1.0)), 1.0, Some(108.0)), Some([640, 108, 640, 612]));
    }
}
