//! Cliente da API /v1 do núcleo. A tela não guarda regra de negócio: pede ao
//! núcleo e mostra o que ele responde, inclusive a mensagem de erro.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Debug, Deserialize)]
pub struct Perfil {
    pub id: i64,
    pub nome: String,
    pub tema: String,
    /// Mostrar o aviso de segredos antes de capturar um terminal.
    #[serde(default = "verdadeiro")]
    pub aviso_captura: bool,
    /// Mostrar o tempo dos agentes na daily, na sprint, na linha do tempo e
    /// na apresentação (desligado por padrão; um núcleo antigo não manda).
    #[serde(default)]
    pub tempo_agentes: bool,
    /// O montador da reunião com IA (ligado por padrão; um núcleo antigo não manda).
    #[serde(default = "verdadeiro")]
    pub montador: bool,
    /// O acabamento da abelha (o código de `mascote::Modelo`) e o nome dela.
    #[serde(default)]
    pub mascote_modelo: String,
    #[serde(default = "nome_da_abelha")]
    pub mascote_nome: String,
    /// A abelha fixa na área de trabalho, num programa à parte.
    #[serde(default)]
    pub abelha_fixa: bool,
    /// O microfone na caixa de mensagem das tarefas (desligado por padrão).
    #[serde(default)]
    pub ditado: bool,
    /// Como a aba Arquivos mostra o texto lido: "tema;letra;largura" (vazio é o padrão).
    #[serde(default)]
    pub leitura: String,
    /// Os comandos falados à abelha, cada item ligado à parte.
    #[serde(flatten)]
    pub voz: OpcoesVoz,
}

/// Os comandos falados (tudo desligado por padrão): clicar na abelha para
/// falar, a resposta falada (com ou sem o efeito leve) e a abelha fixa
/// ouvindo o nome, com a sensibilidade de 1 a 9.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpcoesVoz {
    #[serde(default)]
    pub voz_comandos: bool,
    #[serde(default)]
    pub voz_abelha: bool,
    #[serde(default)]
    pub voz_efeito: bool,
    #[serde(default)]
    pub voz_nome: bool,
    #[serde(default = "sensibilidade_padrao")]
    pub voz_sensibilidade: u8,
    /// A pergunta livre com IA: o que não é comando vai ao Claude Code (usa tokens).
    #[serde(default)]
    pub voz_ia: bool,
    /// O Whisper preferido: "base" ou "small" (vale o outro se só ele estiver baixado).
    #[serde(default = "modelo_padrao")]
    pub voz_modelo: String,
    /// O silêncio que encerra um comando falado, em ms (600 a 3000).
    #[serde(default = "pausa_padrao")]
    pub voz_pausa: u32,
}

impl Default for OpcoesVoz {
    fn default() -> Self {
        OpcoesVoz {
            voz_comandos: false,
            voz_abelha: false,
            voz_efeito: false,
            voz_nome: false,
            voz_sensibilidade: sensibilidade_padrao(),
            voz_ia: false,
            voz_modelo: modelo_padrao(),
            voz_pausa: pausa_padrao(),
        }
    }
}

fn modelo_padrao() -> String {
    "base".into()
}

fn pausa_padrao() -> u32 {
    1200
}

fn sensibilidade_padrao() -> u8 {
    5
}

fn verdadeiro() -> bool {
    true
}

/// O nome da abelha quando o núcleo não manda (um núcleo antigo).
pub const NOME_DA_ABELHA: &str = "Colmeia";

fn nome_da_abelha() -> String {
    NOME_DA_ABELHA.into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conta {
    pub ferramenta: String,
    pub modo: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ferramenta {
    pub id: String,
    pub nome: String,
    pub instalada: bool,
    #[serde(default)]
    pub versao: String,
    pub conta_separada: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Workspace {
    pub id: i64,
    pub nome: String,
    /// Muda com a imagem do workspace ("" sem imagem).
    #[serde(default)]
    pub icone: String,
    #[serde(default)]
    pub conhecimento_auto: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Projeto {
    pub id: i64,
    /// O workspace (para a lousa dele na barra lateral).
    #[serde(default)]
    pub workspace_id: i64,
    pub workspace: String,
    /// A versão da imagem do workspace ("" sem imagem).
    #[serde(default)]
    pub workspace_icone: String,
    /// O que os agentes anotam na base de conhecimento vale sem aprovação.
    #[serde(default)]
    pub workspace_conhecimento_auto: bool,
    pub nome: String,
    pub caminho: String,
    /// "git" ou "pasta" (pasta de trabalho sem git).
    #[serde(default)]
    pub tipo: String,
    pub branch_padrao: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Tarefa {
    pub id: i64,
    pub projeto_id: i64,
    pub titulo: String,
    pub coluna: String,
    pub branch: String,
    /// "pasta" (a do projeto) ou "copia" (cópia isolada em `copia`).
    #[serde(default)]
    pub local: String,
    #[serde(default)]
    pub copia: String,
    /// A última mudança de coluna foi do núcleo (o agente parece esperar você).
    #[serde(default)]
    pub coluna_auto: bool,
    /// O dia local em que a tarefa entrou no Concluído ("2026-10-21"; vazio
    /// fora dele ou num núcleo antigo): base do "Concluído só de hoje".
    #[serde(default)]
    pub concluida_dia: String,
    /// "tarefa" (no quadro) ou "conversa" (só na tela das conversas).
    #[serde(default)]
    pub tipo: String,
}

/// Como um agente terminou.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Fim {
    pub codigo: i64,
    pub erro: bool,
    /// "terminou", "erro", "interrompido", "removido" ou "nucleo_encerrado".
    pub motivo: String,
    /// Hora local, "14:40".
    pub hora: String,
    pub texto: String,
    /// O momento completo (RFC 3339) e o dia local ("2026-10-16"): base do
    /// "Concluído só de hoje" e do histórico por data. Vazios num núcleo antigo.
    #[serde(default)]
    pub em: String,
    #[serde(default)]
    pub data: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Agente {
    pub id: i64,
    pub tarefa_id: i64,
    pub ferramenta: String,
    pub papel: String,
    #[serde(default)]
    pub ativo: bool,
    /// "trabalhando", "ocioso" ou "aguardando" (só com o agente rodando).
    #[serde(default)]
    pub estado: String,
    #[serde(default)]
    pub motivo: String,
    #[serde(default)]
    pub desde_hora: String,
    /// O mesmo momento, em RFC 3339 (UTC).
    #[serde(default)]
    pub desde: String,
    #[serde(default)]
    pub ultimo_fim: Option<Fim>,
}

/// Retrato do perfil numa resposta só, com o número da última mensagem de
/// eventos que ele já inclui.
#[derive(Clone, Debug, Deserialize)]
pub struct Quadro {
    pub seq: u64,
    pub projetos: Vec<Projeto>,
    pub tarefas: Vec<Tarefa>,
    pub agentes: Vec<Agente>,
    /// Pedidos ao agente abertos e os fechados nas últimas horas.
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub pedidos: Vec<Pedido>,
    /// Tarefas com o navegador da Colmeia aberto.
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub navegadores: Vec<i64>,
    /// Pedidos de consulta dos agentes esperando você.
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub aprovacoes: Vec<Aprovacao>,
    /// O uso que a statusLine dos agentes do Claude Code mandou.
    #[serde(default)]
    pub uso: UsoPerfil,
    /// Tarefas cuja frase da reunião o agente está escrevendo agora.
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub frases: Vec<i64>,
    /// Sugestões dos agentes na base de conhecimento, por workspace.
    #[serde(default)]
    pub sugestoes: std::collections::HashMap<i64, usize>,
}

/// O contexto da conversa de um agente: tokens na janela, o tamanho dela e
/// a porcentagem (0 a 100).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ContextoUso {
    pub usado: i64,
    pub tamanho: i64,
    pub porcentagem: f32,
}

/// Um limite da conta (5 horas ou semana): quanto já foi (0 a 100) e quando
/// volta (segundos Unix e o texto da dica, "volta às 14:30").
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct LimiteUso {
    pub porcentagem: f32,
    pub volta: i64,
    #[serde(default)]
    pub volta_texto: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ContextoDoAgente {
    pub agente_id: i64,
    pub contexto: ContextoUso,
}

/// O uso do perfil no retrato do quadro.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct UsoPerfil {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub agentes: Vec<ContextoDoAgente>,
    #[serde(default)]
    pub cinco_horas: Option<LimiteUso>,
    #[serde(default)]
    pub semana: Option<LimiteUso>,
}

/// Algo a mais pedido ao agente da tarefa pela daily, pela sprint ou pela
/// apresentação; a resposta volta para a nota (tipo e período).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Pedido {
    pub id: i64,
    pub tarefa_id: i64,
    #[serde(default)]
    pub agente_id: i64,
    pub tipo: String,
    pub periodo: String,
    pub texto: String,
    /// "fila", "entregue", "respondido", "cancelado" ou "falhou".
    pub estado: String,
    #[serde(default)]
    pub motivo: String,
    #[serde(default)]
    pub criado_em: String,
    #[serde(default)]
    pub entregue_em: String,
    /// Quando fechou (respondido, cancelado ou falhou).
    #[serde(default)]
    pub respondido_em: String,
    /// As mesmas horas, locais ("21:40").
    #[serde(default)]
    pub entregue_hora: String,
    #[serde(default)]
    pub respondido_hora: String,
}

impl Pedido {
    pub fn aberto(&self) -> bool {
        self.estado == "fila" || self.estado == "entregue"
    }
}

/// Para quem o pedido vai, dito pelo núcleo antes do Enviar.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Destino {
    /// "ativo", "reiniciar", "novo" ou "bloqueado".
    pub acao: String,
    #[serde(default)]
    pub agente: Option<Agente>,
    /// Título da conversa que um agente novo retoma ("" é uma conversa nova).
    #[serde(default)]
    pub conversa: String,
    /// A tarefa tem agentes, mas nenhum é Claude Code.
    #[serde(default)]
    pub outros: bool,
    #[serde(default)]
    pub motivo: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PedidoCriado {
    pub pedido: Pedido,
}

/// Se há um Chrome ou Chromium para a Colmeia controlar.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct InfoNavegador {
    pub instalado: bool,
}

/// Um item da pasta da tarefa.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Entrada {
    pub nome: String,
    #[serde(default)]
    pub pasta: bool,
    #[serde(default)]
    pub link: bool,
    #[serde(default)]
    pub ignorada: bool,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub sensivel: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ListaArquivos {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub entradas: Vec<Entrada>,
    #[serde(default)]
    pub mais: bool,
}

/// A pré-visualização de um arquivo da pasta da tarefa.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Previa {
    /// "texto", "imagem", "binario" ou "sensivel".
    pub tipo: String,
    pub caminho_absoluto: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub cortado: bool,
    #[serde(default)]
    pub linhas: usize,
    #[serde(default)]
    pub largura: u32,
    #[serde(default)]
    pub altura: u32,
    #[serde(default)]
    pub formato: String,
}

// Linha do tempo, daily e sprint: os textos vêm prontos do núcleo.

#[derive(Clone, Debug, Deserialize)]
pub struct ItemLinha {
    #[serde(default)]
    pub evento: i64,
    pub hora: String,
    pub tipo: String,
    pub texto: String,
    #[serde(default)]
    pub projeto: String,
    #[serde(default)]
    pub tarefa_id: i64,
    #[serde(default)]
    pub removida: bool,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub anexos: Vec<i64>,
    /// Os anexos que são vídeos (não têm miniatura).
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub videos: Vec<i64>,
    /// O texto sem o nome da tarefa (para o cartão da tarefa).
    #[serde(default)]
    pub curto: String,
    /// Título e coluna da tarefa agora.
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub coluna: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Dia {
    pub dia: String,
    pub titulo: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub itens: Vec<ItemLinha>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PaginaLinha {
    pub dias: Vec<Dia>,
    /// Próxima página (eventos mais antigos); 0 quando acabou.
    pub proximo: i64,
    pub perfil_criado_em: String,
    /// A página pode ter o tempo dos agentes (a opção do perfil, quando foi montada).
    #[serde(default)]
    pub tempo_agentes: bool,
}

/// Uma lista que pode vir como `null` (um núcleo antigo manda assim quando
/// está vazia): vira lista vazia em vez de quebrar a resposta inteira.
fn lista_ou_nulo<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

/// O resumo da daily do núcleo: a página só usa `vazio` e o tempo (o texto
/// e os blocos vêm do deck da apresentação; o texto do núcleo fica para a
/// abelha e a voz).
#[derive(Clone, Debug, Deserialize)]
pub struct Daily {
    pub vazio: bool,
    #[serde(default)]
    pub tempo_agentes: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Captura {
    pub anexo: i64,
    #[serde(default)]
    pub tarefa_id: i64,
    pub texto: String,
    pub dia: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Sprint {
    /// DD/MM/AAAA.
    pub de: String,
    pub ate: String,
    pub periodo: String,
    pub capturas: Vec<Captura>,
    pub texto: String,
    pub markdown: String,
    pub vazio: bool,
    #[serde(default)]
    pub tempo_agentes: bool,
}

/// O que o núcleo devolve ao receber uma imagem.
#[derive(Clone, Debug, Deserialize)]
pub struct Anexo {
    pub id: i64,
    /// Onde a imagem ficou, para mandar ao agente numa mensagem.
    pub caminho: String,
}

/// O que é um anexo e onde ele está (para abrir um vídeo no reprodutor).
#[derive(Clone, Debug, Deserialize)]
pub struct InfoAnexo {
    pub caminho: String,
}

/// Uma mensagem do histórico de um agente.
#[derive(Clone, Debug, Deserialize)]
pub struct MensagemGuardada {
    pub texto: String,
}

// Apresentação da daily e da sprint (um slide por tarefa).

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NumerosCapa {
    #[serde(default)]
    pub concluidas: usize,
    #[serde(default)]
    pub revisao: usize,
    #[serde(default)]
    pub aguardando: usize,
    #[serde(default)]
    pub trabalhando: usize,
    /// Sessões que pararam com erro no período.
    #[serde(default)]
    pub erros: usize,
    /// Todas as tarefas criadas no período.
    #[serde(default)]
    pub novas: usize,
    #[serde(default)]
    pub tempo_s: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ParteCapa {
    pub titulo: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub tarefas: Vec<i64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Capa {
    #[serde(default)]
    pub numeros: NumerosCapa,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub destaques: Vec<String>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub partes: Vec<ParteCapa>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub novas: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Feito {
    #[serde(default)]
    pub parte: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub itens: Vec<String>,
    #[serde(default)]
    pub mais: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NumerosSlide {
    #[serde(default)]
    pub tempo_s: i64,
    #[serde(default)]
    pub sessoes: usize,
    #[serde(default)]
    pub erros: usize,
    #[serde(default)]
    pub capturas: usize,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct AnexoSlide {
    pub id: i64,
    /// "imagem" ou "video".
    pub tipo: String,
    #[serde(default)]
    pub nome: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub largura: u32,
    #[serde(default)]
    pub altura: u32,
    /// Uma página publicada levada para a reunião: o slide mostra como
    /// seção com o título, aberta ou fechada (do jeito que ficou).
    #[serde(default)]
    pub pagina: i64,
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub fechada: bool,
}

impl AnexoSlide {
    pub fn video(&self) -> bool {
        self.tipo == "video"
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NotaAnterior {
    pub texto: String,
    pub periodo: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Slide {
    pub tarefa_id: i64,
    pub titulo: String,
    /// O título da tarefa, quando ela ganhou outro na sprint.
    #[serde(default)]
    pub titulo_original: String,
    #[serde(default)]
    pub projeto: String,
    #[serde(default)]
    pub coluna: String,
    /// concluidas, revisao, aguardando, trabalhando, erros ou outras.
    #[serde(default)]
    pub grupo: String,
    #[serde(default)]
    pub removida: bool,
    /// Os dias (AAAA-MM-DD) em que a tarefa foi criada e em que concluiu
    /// (vazio fora do Concluído), para situar a tarefa no tempo.
    #[serde(default)]
    pub criada_em: String,
    #[serde(default)]
    pub concluida_em: String,
    /// O projeto da tarefa ("estudos · loja-web" com mais de um workspace):
    /// com mais de uma seção, a página e a apresentação separam por ela.
    #[serde(default)]
    pub secao: String,
    /// O id do projeto da seção (dois workspaces podem ter o mesmo nome).
    #[serde(default)]
    pub secao_id: i64,
    /// Na sprint, o assunto da tarefa (a seção é ele; `secao_id` fica negativo).
    #[serde(default)]
    pub assunto_id: i64,
    /// O workspace, quando o recorte tem mais de um.
    #[serde(default)]
    pub workspace: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub partes: Vec<String>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub feito: Vec<Feito>,
    #[serde(default)]
    pub numeros: NumerosSlide,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub anexos: Vec<AnexoSlide>,
    #[serde(default)]
    pub nota: String,
    /// Versão da nota (quando foi gravada): vai junto ao salvar.
    #[serde(default)]
    pub nota_versao: String,
    #[serde(default)]
    pub nota_anterior: Option<NotaAnterior>,
    /// A lousa da tarefa, quando tem itens (os itens vêm sob demanda).
    #[serde(default)]
    pub lousa: Option<ResumoLousa>,
    /// As páginas levadas para a reunião, separadas dos `anexos` ao chegar
    /// o deck (os anexos ficam só com as capturas e os vídeos).
    #[serde(skip)]
    pub paginas: Vec<AnexoSlide>,
    /// O que a reunião mostra da tarefa: o tópico e a frase do slide e os
    /// cartões da coluna dela na lousa da reunião (o núcleo manda sempre).
    #[serde(default)]
    pub montagem: Option<Montagem>,
    /// Já foi apresentada nesta reunião (a ordem da pauta já vem aplicada).
    #[serde(default)]
    pub apresentada: bool,
}

/// Um cartão da coluna da tarefa na lousa da reunião: uma nota (título e
/// texto) ou uma imagem (anexo) com legenda.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Cartao {
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub imagem: i64,
    #[serde(default)]
    pub legenda: String,
    /// Num cartão de texto, as imagens da tarefa que mostram o que ele diz:
    /// clicar no cartão leva a galeria até elas.
    #[serde(default, deserialize_with = "lista_ou_nulo", skip_serializing_if = "Vec::is_empty")]
    pub imagens: Vec<i64>,
}

/// A montagem de uma tarefa para a reunião (pacote montagem do núcleo).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Montagem {
    #[serde(default)]
    pub tarefa_id: i64,
    #[serde(default)]
    pub topico: String,
    #[serde(default)]
    pub frase: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub cartoes: Vec<Cartao>,
    /// "simples" (sem IA) ou "montador" (com IA).
    #[serde(default)]
    pub origem: String,
    #[serde(default)]
    pub montada_em: String,
}

impl Montagem {
    /// A montagem foi feita pelo montador com IA.
    pub fn com_ia(&self) -> bool {
        self.origem == "montador"
    }

    /// A montagem foi escrita por você na tela.
    pub fn sua(&self) -> bool {
        self.origem == "sua"
    }

    /// A montagem foi escrita pelo agente da tarefa.
    pub fn do_agente(&self) -> bool {
        self.origem == "agente"
    }
}

/// A reunião de uma montagem: cada tarefa tem uma para a daily (da nota da
/// daily do dia) e outra para a sprint (da nota da sprint).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reuniao {
    /// "daily" ou "sprint".
    pub tipo: String,
    /// O período das notas do deck (o dia, ou "de..ate").
    pub periodo: String,
}

impl Reuniao {
    /// A reunião de um deck.
    pub fn do_deck(deck: &Deck) -> Self {
        Reuniao { tipo: deck.tipo.clone(), periodo: deck.chave_nota.clone() }
    }

    pub fn sprint(&self) -> bool {
        self.tipo == "sprint"
    }

    fn consulta(&self) -> String {
        format!("?reuniao={}&periodo={}", codificar_url(&self.tipo), codificar_url(&self.periodo))
    }
}

/// Refaz a montagem simples agora; com `com_agente`, o montador roda em
/// seguida e a tela recebe "montagem.mudou".
pub fn remontar(tarefa: i64, reuniao: &Reuniao, com_agente: bool) -> Result<Montagem, String> {
    chamar("POST", &format!("/v1/tarefas/{tarefa}/montagem{}", reuniao.consulta()), Some(json!({ "com_agente": com_agente })))
}

/// Grava a montagem escrita por você (a frase e os cartões): ela fica com
/// origem "sua" e o núcleo não a troca sozinho; só o remontar troca.
pub fn gravar_montagem(tarefa: i64, reuniao: &Reuniao, topico: &str, frase: &str, cartoes: &[Cartao]) -> Result<Montagem, String> {
    chamar("PUT", &format!("/v1/tarefas/{tarefa}/montagem{}", reuniao.consulta()), Some(json!({ "topico": topico, "frase": frase, "cartoes": cartoes })))
}

/// Troca as imagens ligadas ao cartão de texto `cartao` (a posição dele na
/// lista da montagem) sem mudar a origem da montagem. Lista vazia desliga.
pub fn ligar_imagens(tarefa: i64, reuniao: &Reuniao, cartao: usize, imagens: &[i64]) -> Result<Montagem, String> {
    chamar("PUT", &format!("/v1/tarefas/{tarefa}/montagem/imagens{}", reuniao.consulta()), Some(json!({ "cartao": cartao, "imagens": imagens })))
}

pub fn definir_montador(perfil: i64, ligado: bool) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "montador": ligado }))).map(|_| ())
}

/// A lousa de uma tarefa no slide: o id e quantos itens ela tem.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct ResumoLousa {
    pub id: i64,
    #[serde(default)]
    pub elementos: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Deck {
    /// "daily" ou "sprint".
    pub tipo: String,
    pub titulo: String,
    #[serde(default)]
    pub periodo: String,
    /// Período das notas deste deck (o dia, ou "de..ate").
    #[serde(default)]
    pub chave_nota: String,
    /// O deck é de uma sprint fixa: os títulos dela valem e podem mudar.
    #[serde(default)]
    pub sprint_id: i64,
    /// Os assuntos da sprint fixa, na ordem (os vazios também).
    #[serde(default)]
    pub assuntos: Vec<Assunto>,
    #[serde(default)]
    pub capa: Capa,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub slides: Vec<Slide>,
    #[serde(default)]
    pub mais: usize,
    #[serde(default)]
    pub vazio: bool,
    /// Os números e os textos podem ter o tempo dos agentes.
    #[serde(default)]
    pub tempo_agentes: bool,
    /// As tarefas tiradas da daily de hoje (só na daily), para trazer de volta.
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub fora: Vec<TarefaFora>,
    /// Quantas tarefas já foram marcadas como apresentadas nesta reunião e,
    /// na daily, a hora ("09:41") em que a de hoje foi apresentada.
    #[serde(default)]
    pub apresentadas: usize,
    #[serde(default)]
    pub fechada_em: String,
}

/// Uma tarefa tirada da daily de hoje.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TarefaFora {
    pub tarefa_id: i64,
    pub titulo: String,
    #[serde(default)]
    pub projeto: String,
}

// Lousa (quadro livre) do workspace e da tarefa.

/// De quem é a lousa: um workspace, uma tarefa, a daily de um dia do perfil
/// ou uma sprint (só um dos quatro). O dia vai como AAAAMMDD (o núcleo fala
/// "AAAA-MM-DD"), para a chave continuar copiável.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub struct DonoLousa {
    #[serde(default, skip_serializing_if = "zero")]
    pub workspace_id: i64,
    #[serde(default, skip_serializing_if = "zero")]
    pub tarefa_id: i64,
    #[serde(default, skip_serializing_if = "zero")]
    pub perfil_id: i64,
    #[serde(default, skip_serializing_if = "zero", serialize_with = "dia_para_texto", deserialize_with = "dia_de_texto")]
    pub dia: i64,
    #[serde(default, skip_serializing_if = "zero")]
    pub sprint_id: i64,
}

impl DonoLousa {
    pub fn workspace(id: i64) -> DonoLousa {
        DonoLousa { workspace_id: id, ..Default::default() }
    }

    pub fn tarefa(id: i64) -> DonoLousa {
        DonoLousa { tarefa_id: id, ..Default::default() }
    }

    /// A lousa da daily do dia ("AAAA-MM-DD") do perfil.
    pub fn daily(perfil: i64, dia: &str) -> DonoLousa {
        DonoLousa { perfil_id: perfil, dia: dia_como_numero(dia), ..Default::default() }
    }

    pub fn sprint(id: i64) -> DonoLousa {
        DonoLousa { sprint_id: id, ..Default::default() }
    }

    /// A lousa é a de uma daily ou de uma sprint.
    pub fn da_reuniao(&self) -> bool {
        self.dia != 0 || self.sprint_id != 0
    }

    /// O dia como o núcleo fala ("AAAA-MM-DD"), vazio sem dia.
    pub fn dia_texto(&self) -> String {
        if self.dia == 0 {
            return String::new();
        }
        format!("{:04}-{:02}-{:02}", self.dia / 10000, self.dia / 100 % 100, self.dia % 100)
    }
}

/// "2026-11-13" vira 20261113 (0 se não for uma data).
pub fn dia_como_numero(dia: &str) -> i64 {
    let partes: Vec<i64> = dia.split('-').filter_map(|p| p.parse().ok()).collect();
    match partes[..] {
        [a, m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) => a * 10000 + m * 100 + d,
        _ => 0,
    }
}

fn dia_para_texto<S: serde::Serializer>(dia: &i64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&DonoLousa { dia: *dia, ..Default::default() }.dia_texto())
}

fn dia_de_texto<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    let texto: Option<String> = Option::deserialize(d)?;
    Ok(texto.map_or(0, |t| dia_como_numero(&t)))
}

fn zero(v: &i64) -> bool {
    *v == 0
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct InfoLousa {
    pub id: i64,
    #[serde(default)]
    pub dono: DonoLousa,
}

/// O tipo de um item da lousa.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum TipoElemento {
    #[default]
    Nota,
    Texto,
    Codigo,
    Imagem,
    Video,
    Tarefa,
    Ligacao,
}

impl TipoElemento {
    /// Nota, texto e código: os que têm texto editável e trocam de tipo entre si.
    pub fn de_texto(self) -> bool {
        matches!(self, TipoElemento::Nota | TipoElemento::Texto | TipoElemento::Codigo)
    }
}

/// O que a tela precisa do anexo de uma imagem ou de um vídeo.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct AnexoDoElemento {
    #[serde(default)]
    pub nome: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub largura: u32,
    #[serde(default)]
    pub altura: u32,
}

/// Um item da lousa, em unidades do quadro (1 = 1 px a 100%).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ElementoLousa {
    pub id: i64,
    #[serde(default)]
    pub lousa_id: i64,
    pub tipo: TipoElemento,
    pub x: f32,
    pub y: f32,
    pub largura: f32,
    pub altura: f32,
    #[serde(default)]
    pub z: i64,
    #[serde(default)]
    pub cor: String,
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub anexo_id: i64,
    #[serde(default)]
    pub anexo: Option<AnexoDoElemento>,
    #[serde(default)]
    pub tarefa_ref: i64,
    #[serde(default)]
    pub de: i64,
    #[serde(default)]
    pub para: i64,
    /// "voce", "agente" ou "montador" (o núcleo, na lousa da reunião).
    #[serde(default)]
    pub autor: String,
    #[serde(default)]
    pub agente_id: i64,
    /// A tarefa da peça montada pelo núcleo (0 nas outras).
    #[serde(default)]
    pub montagem_de: i64,
    #[serde(default)]
    pub versao: i64,
    #[serde(default)]
    pub atualizado_em: String,
    /// Revisão local: muda a cada mudança (sua ou do núcleo) e invalida o
    /// cache de desenho do item. Não vai para o núcleo.
    #[serde(skip)]
    pub rev: u64,
}

impl ElementoLousa {
    pub fn do_agente(&self) -> bool {
        self.autor == "agente"
    }
}

/// A lousa aberta e os itens dela.
#[derive(Clone, Debug, Deserialize)]
pub struct LousaAberta {
    pub lousa: InfoLousa,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub elementos: Vec<ElementoLousa>,
}

/// Uma ponta de ligação num lote: o id de um item ou o ref de um criado no mesmo lote.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Ponta {
    Id(i64),
    Ref(String),
}

/// Um item a criar.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct NovoElemento {
    pub tipo: TipoElemento,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largura: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub altura: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cor: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub titulo: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub texto: String,
    #[serde(skip_serializing_if = "zero")]
    pub anexo_id: i64,
    #[serde(skip_serializing_if = "zero")]
    pub tarefa_ref: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub de: Option<Ponta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub para: Option<Ponta>,
}

/// Só os campos que mudaram.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CamposElemento {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largura: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub altura: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub titulo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texto: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tipo: Option<TipoElemento>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub de: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub para: Option<i64>,
}

/// Uma operação de um lote da lousa.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Operacao {
    Criar { r#ref: String, elemento: NovoElemento },
    Alterar { id: i64, versao: i64, campos: CamposElemento },
    Remover { id: i64, versao: i64 },
}

/// O que o núcleo respondeu a um lote.
#[derive(Clone, Debug, PartialEq)]
pub enum LoteGravado {
    /// Gravou: os itens como ficaram, os removidos (inclusive as ligações
    /// levadas junto) e o id de cada ref criado.
    Ok { elementos: Vec<ElementoLousa>, removidos: Vec<i64>, refs: HashMap<String, i64> },
    /// Alguma versão não bateu: nada foi gravado; o estado atual do que mudou.
    Mudou { elementos: Vec<ElementoLousa>, removidos: Vec<i64> },
}

#[derive(Deserialize)]
struct RespostaLote {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    elementos: Vec<ElementoLousa>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    removidos: Vec<i64>,
    #[serde(default)]
    refs: HashMap<String, i64>,
}

pub fn abrir_lousa(dono: DonoLousa) -> Result<LousaAberta, String> {
    if dono.dia != 0 {
        return chamar("POST", &format!("/v1/perfis/{}/daily/lousa", dono.perfil_id), Some(json!({ "dia": dono.dia_texto() })));
    }
    let caminho = if dono.sprint_id != 0 {
        format!("/v1/sprints/{}/lousa", dono.sprint_id)
    } else if dono.workspace_id != 0 {
        format!("/v1/workspaces/{}/lousa", dono.workspace_id)
    } else {
        format!("/v1/tarefas/{}/lousa", dono.tarefa_id)
    };
    chamar("POST", &caminho, None)
}

pub fn ler_lousa(id: i64) -> Result<LousaAberta, String> {
    chamar("GET", &format!("/v1/lousas/{id}"), None)
}

/// Grava um lote (tudo ou nada).
pub fn gravar_lousa(id: i64, operacoes: &[Operacao]) -> Result<LoteGravado, String> {
    let corpo = json!({ "operacoes": operacoes }).to_string();
    let (status, resposta) = canal::pedir_com_corpo("POST", &format!("/v1/lousas/{id}/operacoes"), Some(&corpo))?;
    let ler = |r: &str| serde_json::from_str::<RespostaLote>(r).map_err(|e| inesperada("/v1/lousas/operacoes", e));
    match status {
        200 => ler(&resposta).map(|r| LoteGravado::Ok { elementos: r.elementos, removidos: r.removidos, refs: r.refs }),
        409 => ler(&resposta).map(|r| LoteGravado::Mudou { elementos: r.elementos, removidos: r.removidos }),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// O anexo de uma lousa que acabou de chegar ao núcleo.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct AnexoLousa {
    pub id: i64,
    #[serde(default)]
    pub largura: u32,
    #[serde(default)]
    pub altura: u32,
    #[serde(default)]
    pub bytes: u64,
}

/// Uma imagem já em PNG (colada) para a lousa: anexo do perfil, fora da linha do tempo.
pub fn anexar_png_na_lousa(perfil: i64, png: &[u8]) -> Result<AnexoLousa, String> {
    let (status, corpo) = canal::pedir_bytes("POST", &format!("/v1/perfis/{perfil}/anexos?origem=colagem&lousa=1"), "image/png", png)?;
    resposta_anexo_lousa(status, &corpo)
}

/// Uma foto ou um vídeo do disco para a lousa.
pub fn anexar_arquivo_na_lousa(perfil: i64, arquivo: &std::path::Path) -> Result<AnexoLousa, String> {
    let (tipo, video) = tipo_do_arquivo(arquivo).ok_or("formato não aceito")?;
    let nome = arquivo.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let nome = codificar_url(&nome.chars().take(200).collect::<String>());
    let caminho = if video {
        format!("/v1/perfis/{perfil}/videos?lousa=1&nome={nome}")
    } else {
        format!("/v1/perfis/{perfil}/anexos?origem=arquivo&lousa=1&nome={nome}")
    };
    let (status, corpo) = canal::pedir_arquivo("POST", &caminho, tipo, arquivo, |_, _| {})?;
    resposta_anexo_lousa(status, &corpo)
}

fn resposta_anexo_lousa(status: u16, corpo: &[u8]) -> Result<AnexoLousa, String> {
    let corpo = String::from_utf8_lossy(corpo);
    if !(200..300).contains(&status) {
        return Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status)));
    }
    serde_json::from_str(&corpo).map_err(|e| inesperada("/v1/perfis/anexos", e))
}

/// Uma conversa do Claude Code guardada para a pasta da tarefa.
#[derive(Clone, Debug, Deserialize)]
pub struct Sessao {
    pub id: String,
    pub titulo: String,
    pub alterada: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Sessoes {
    pub sessoes: Vec<Sessao>,
    /// O Claude Code está aberto nesta pasta fora da Colmeia.
    pub aberto_fora: bool,
}

/// Como criar a tarefa: onde os agentes trabalham e, numa cópia isolada, de qual branch.
pub struct NovaTarefa<'a> {
    pub titulo: &'a str,
    pub branch: &'a str,
    pub copia: bool,
    /// "conversa": uma conversa solta, fora do quadro (vazio é tarefa).
    pub tipo: &'a str,
    /// Com cópia: criar a branch a partir de `base`, ou usar uma que já existe.
    pub nova: bool,
    pub base: &'a str,
}

#[derive(Deserialize)]
struct Erro {
    erro: String,
}

/// Começo da mensagem quando o núcleo responde algo que a tela não entende.
/// O detalhe (do serde, em inglês) vai só para o log, nunca para a tela.
/// O erro de uma resposta sem o corpo de erro do núcleo. Um 404 assim é de
/// rota que o núcleo não conhece: o núcleo em uso é anterior à tela (a
/// instalação troca os arquivos, mas o núcleo só muda ao reiniciar).
fn erro_sem_corpo(status: impl std::fmt::Display) -> String {
    let status = status.to_string();
    if status.starts_with("404") {
        "o núcleo em uso é de uma versão anterior: feche os agentes, rode colmeia-nucleo --encerrar e abra a Colmeia de novo".to_string()
    } else {
        format!("erro {status} do núcleo")
    }
}

const INESPERADA: &str = "resposta inesperada do núcleo";

/// O erro é de conexão (o núcleo não está lá): a faixa do topo já avisa.
pub fn erro_de_conexao(e: &str) -> bool {
    e.starts_with("núcleo indisponível") || e.starts_with("sem token do núcleo")
}

/// O núcleo respondeu algo que a tela não entende.
pub fn erro_inesperado(e: &str) -> bool {
    e.starts_with(INESPERADA)
}

fn inesperada(caminho: &str, e: impl std::fmt::Display) -> String {
    let caminho = caminho.split('?').next().unwrap_or_default();
    eprintln!("{INESPERADA} em {caminho}: {e}");
    format!("{INESPERADA}.")
}

fn chamar<T: DeserializeOwned>(metodo: &str, caminho: &str, corpo: Option<serde_json::Value>) -> Result<T, String> {
    chamar_ate(metodo, caminho, corpo, std::time::Duration::from_secs(10))
}

/// O mesmo, esperando a resposta até `espera` (o Claude Code gerando a sprint).
fn chamar_ate<T: DeserializeOwned>(metodo: &str, caminho: &str, corpo: Option<serde_json::Value>, espera: std::time::Duration) -> Result<T, String> {
    let corpo = corpo.map(|c| c.to_string());
    let (status, resposta) = canal::pedir_com_corpo_ate(metodo, caminho, corpo.as_deref(), espera)?;
    if !(200..300).contains(&status) {
        // O núcleo explica o problema em português; é essa mensagem que a tela mostra.
        return Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status)));
    }
    serde_json::from_str(&resposta).map_err(|e| inesperada(caminho, e))
}

#[derive(Deserialize)]
struct Ok {}

pub fn ferramentas() -> Result<Vec<Ferramenta>, String> {
    chamar("GET", "/v1/ferramentas", None)
}

pub fn perfis() -> Result<Vec<Perfil>, String> {
    chamar("GET", "/v1/perfis", None)
}

pub fn criar_perfil(nome: &str, tema: &str) -> Result<Perfil, String> {
    chamar("POST", "/v1/perfis", Some(json!({ "nome": nome, "tema": tema })))
}

pub fn definir_tema(perfil: i64, tema: &str) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "tema": tema }))).map(|_| ())
}

pub fn definir_aviso_captura(perfil: i64, mostrar: bool) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "aviso_captura": mostrar }))).map(|_| ())
}

pub fn definir_mascote(perfil: i64, modelo: &str, nome: &str) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "mascote_modelo": modelo, "mascote_nome": nome }))).map(|_| ())
}

pub fn definir_abelha_fixa(perfil: i64, ligada: bool) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "abelha_fixa": ligada }))).map(|_| ())
}

pub fn definir_leitura(perfil: i64, leitura: &str) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "leitura": leitura }))).map(|_| ())
}

pub fn definir_ditado(perfil: i64, ligado: bool) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "ditado": ligado }))).map(|_| ())
}

/// O modelo de voz no núcleo: "ausente", "baixando", "pronto" ou "erro".
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct EstadoVoz {
    pub estado: String,
    #[serde(default)]
    pub baixados: i64,
    #[serde(default)]
    pub tamanho: i64,
    #[serde(default)]
    pub erro: String,
    /// O arquivo do modelo, só quando está pronto.
    #[serde(default)]
    pub caminho: String,
}

pub fn estado_voz() -> Result<EstadoVoz, String> {
    chamar("GET", "/v1/voz", None)
}

/// Começa a baixar o modelo; quando ele fica pronto, o núcleo liga o ditado do perfil.
pub fn baixar_voz(perfil: i64) -> Result<EstadoVoz, String> {
    chamar("POST", &format!("/v1/perfis/{perfil}/voz/baixar"), None)
}

/// Baixa o Whisper e, pronto, liga o que foi pedido ("ditado" ou "comandos").
pub fn baixar_voz_e_ligar(perfil: i64, ligar: &str) -> Result<EstadoVoz, String> {
    chamar("POST", &format!("/v1/perfis/{perfil}/voz/baixar"), Some(json!({ "ligar": ligar })))
}

/// Muda opções dos comandos falados (só os campos dados).
pub fn definir_voz(perfil: i64, campos: serde_json::Value) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(campos)).map(|_| ())
}

/// A voz da abelha (Kokoro) no núcleo; "indisponivel" num sistema sem pacote.
pub fn estado_fala() -> Result<EstadoVoz, String> {
    chamar("GET", "/v1/voz/fala", None)
}

/// Baixa a voz da abelha; pronta, ela liga no perfil.
pub fn baixar_fala(perfil: i64) -> Result<EstadoVoz, String> {
    chamar("POST", &format!("/v1/perfis/{perfil}/voz/fala/baixar"), None)
}

pub fn cancelar_fala() -> Result<(), String> {
    chamar::<serde_json::Value>("POST", "/v1/voz/fala/cancelar", None).map(|_| ())
}

/// Apaga a voz da abelha do disco (ela desliga em todos os perfis).
pub fn remover_fala() -> Result<EstadoVoz, String> {
    chamar("DELETE", "/v1/voz/fala", None)
}

/// O Whisper small (opcional): o estado, baixar (pronto, vira o preferido do
/// perfil), cancelar e apagar.
pub fn estado_small() -> Result<EstadoVoz, String> {
    chamar("GET", "/v1/voz/small", None)
}

pub fn baixar_small(perfil: i64) -> Result<EstadoVoz, String> {
    chamar("POST", &format!("/v1/perfis/{perfil}/voz/small/baixar"), None)
}

pub fn cancelar_small() -> Result<(), String> {
    chamar::<serde_json::Value>("POST", "/v1/voz/small/cancelar", None).map(|_| ())
}

pub fn remover_small() -> Result<EstadoVoz, String> {
    chamar("DELETE", "/v1/voz/small", None)
}

pub fn cancelar_voz() -> Result<(), String> {
    chamar::<serde_json::Value>("POST", "/v1/voz/cancelar", None).map(|_| ())
}

/// Apaga o modelo do disco (o ditado desliga em todos os perfis).
pub fn remover_voz() -> Result<EstadoVoz, String> {
    chamar("DELETE", "/v1/voz/modelo", None)
}

pub fn definir_tempo_agentes(perfil: i64, mostrar: bool) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/perfis/{perfil}"), Some(json!({ "tempo_agentes": mostrar }))).map(|_| ())
}

/// De onde a linha do tempo, a daily, a sprint e a apresentação olham: o
/// perfil inteiro, um workspace (todos os projetos dele) ou um projeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recorte {
    Perfil,
    Workspace(i64),
    Projeto(i64),
}

impl Recorte {
    /// O pedaço da consulta ("&workspace=2"), vazio no perfil.
    pub fn consulta(&self) -> String {
        match self {
            Recorte::Perfil => String::new(),
            Recorte::Workspace(id) => format!("&workspace={id}"),
            Recorte::Projeto(id) => format!("&projeto={id}"),
        }
    }
}

pub fn quadro(perfil: i64) -> Result<Quadro, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/quadro"), None)
}

/// Uma página da linha do tempo; `antes` é o `proximo` da anterior (0 = a primeira).
pub fn linha_do_tempo(perfil: i64, recorte: Recorte, antes: i64) -> Result<PaginaLinha, String> {
    let mut caminho = format!("/v1/perfis/{perfil}/linha-do-tempo?limite=200{}", recorte.consulta());
    if antes > 0 {
        caminho += &format!("&antes={antes}");
    }
    chamar("GET", &caminho, None)
}

pub fn daily(perfil: i64, recorte: Recorte) -> Result<Daily, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/resumo?tipo=daily{}", recorte.consulta()), None)
}

/// Período de uma sprint. As datas relativas são calculadas pelo núcleo, que sabe o fuso.
#[derive(Clone, Debug, PartialEq)]
pub enum PeriodoSprint {
    Ultimos(u32),
    MesAtual,
    /// AAAA-MM-DD.
    Datas(String, String),
    /// Uma sprint fixa do perfil (com os títulos dela).
    Fixa(i64),
}

/// Uma sprint: um período fixo do perfil (AAAA-MM-DD, inclusive).
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct SprintFixa {
    pub id: i64,
    pub inicio: String,
    pub fim: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct ListaSprints {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub sprints: Vec<SprintFixa>,
    /// A que tem hoje (o núcleo cria se ainda não existir).
    #[serde(default)]
    pub atual: i64,
}

pub fn listar_sprints(perfil: i64) -> Result<ListaSprints, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/sprints"), None)
}

pub fn editar_sprint(id: i64, inicio: &str, fim: &str) -> Result<SprintFixa, String> {
    chamar("PATCH", &format!("/v1/sprints/{id}"), Some(json!({ "inicio": inicio, "fim": fim })))
}

/// Um assunto da sprint: junta tarefas de projetos diferentes na reunião.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Assunto {
    pub id: i64,
    pub nome: String,
    /// A fala do assunto na reunião: escrita por você ("voce") ou gerada
    /// pela IA ("ia", com `texto_tarefas` tarefas). Vazia, sem fala.
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub texto_origem: String,
    #[serde(default)]
    pub texto_tarefas: i64,
}

/// Grava a fala do assunto escrita por você (vazia apaga).
pub fn texto_do_assunto(id: i64, texto: &str) -> Result<Assunto, String> {
    chamar("PUT", &format!("/v1/assuntos/{id}/texto"), Some(json!({ "texto": texto })))
}

/// Pede ao Claude Code a fala do assunto com as tarefas dele que ficaram na
/// sprint (no recorte da página); espera a resposta.
pub fn gerar_texto_do_assunto(id: i64, recorte: Recorte) -> Result<Assunto, String> {
    let caminho = format!("/v1/assuntos/{id}/texto/gerar?{}", recorte.consulta().trim_start_matches('&'));
    chamar_ate("POST", &caminho, Some(json!({})), std::time::Duration::from_secs(200))
}

/// Tira a tarefa da sprint fixa (`fora`) ou a traz de volta; a daily e a
/// linha do tempo continuam com ela.
pub fn tirar_da_sprint(sprint: i64, tarefa: i64, fora: bool) -> Result<(), String> {
    sem_conteudo("PUT", &format!("/v1/sprints/{sprint}/fora/{tarefa}"), Some(json!({ "fora": fora })))
}

pub fn criar_assunto(sprint: i64, nome: &str) -> Result<Assunto, String> {
    chamar("POST", &format!("/v1/sprints/{sprint}/assuntos"), Some(json!({ "nome": nome })))
}

pub fn renomear_assunto(id: i64, nome: &str) -> Result<Assunto, String> {
    chamar("PATCH", &format!("/v1/assuntos/{id}"), Some(json!({ "nome": nome })))
}

pub fn remover_assunto(id: i64) -> Result<(), String> {
    sem_conteudo("DELETE", &format!("/v1/assuntos/{id}"), None)
}

/// Põe as tarefas no assunto; 0 tira do assunto (voltam ao projeto).
pub fn assunto_das_tarefas(sprint: i64, tarefas: &[i64], assunto: i64) -> Result<(), String> {
    sem_conteudo("PUT", &format!("/v1/sprints/{sprint}/assuntos/tarefas"), Some(json!({ "tarefas": tarefas, "assunto": assunto })))
}

#[derive(Deserialize)]
pub struct Repetidos {
    pub assuntos: i64,
}

/// Traz os assuntos da sprint anterior; diz quantos vieram.
pub fn repetir_assuntos(sprint: i64) -> Result<Repetidos, String> {
    chamar("POST", &format!("/v1/sprints/{sprint}/assuntos/repetir"), None)
}

/// "Gerar sprint com IA": o que o Claude Code propõe para cada tarefa, ao
/// lado de como está, e o número para aceitar ou descartar.
#[derive(Deserialize, Clone, Debug)]
pub struct Proposta {
    pub id: i64,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub itens: Vec<ItemProposta>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ItemProposta {
    pub tarefa_id: i64,
    pub titulo: String,
    pub descricao: String,
    /// Vazio: sem assunto.
    #[serde(default)]
    pub assunto: String,
    #[serde(default)]
    pub projeto: String,
    #[serde(default)]
    pub antes: AntesProposta,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct AntesProposta {
    #[serde(default)]
    pub titulo: String,
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub assunto: String,
}

/// Pede a proposta da sprint ao Claude Code (pelo núcleo). Espera mais que
/// o prazo do núcleo para o agente responder (3 minutos).
pub fn gerar_sprint(perfil: i64, recorte: Recorte, sprint: i64, pedido: &str) -> Result<Proposta, String> {
    let caminho = format!("/v1/perfis/{perfil}/sprints/gerar?sprint={sprint}{}", recorte.consulta());
    chamar_ate("POST", &caminho, Some(json!({ "pedido": pedido })), std::time::Duration::from_secs(200))
}

/// Grava a proposta: títulos, descrições e assuntos da sprint.
pub fn aceitar_proposta(id: i64) -> Result<(), String> {
    sem_conteudo("POST", &format!("/v1/propostas/{id}/aceitar"), None)
}

pub fn descartar_proposta(id: i64) -> Result<(), String> {
    sem_conteudo("DELETE", &format!("/v1/propostas/{id}"), None)
}

/// O título da tarefa só nesta sprint; vazio volta ao da tarefa.
pub fn titulo_sprint(sprint: i64, tarefa: i64, titulo: &str) -> Result<(), String> {
    sem_conteudo("PUT", &format!("/v1/sprints/{sprint}/titulos/{tarefa}"), Some(json!({ "titulo": titulo })))
}

pub fn sprint(perfil: i64, recorte: Recorte, periodo: &PeriodoSprint) -> Result<Sprint, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/resumo?tipo=sprint&{}{}", consulta_periodo(periodo), recorte.consulta()), None)
}

fn consulta_periodo(periodo: &PeriodoSprint) -> String {
    match periodo {
        PeriodoSprint::Ultimos(n) => format!("ultimos={n}"),
        PeriodoSprint::MesAtual => "mes=atual".into(),
        PeriodoSprint::Datas(de, ate) => format!("de={de}&ate={ate}"),
        PeriodoSprint::Fixa(id) => format!("sprint={id}"),
    }
}

/// Manda um PNG ao núcleo, anexado à tarefa. `origem`: captura ou mensagem;
/// `agente`: de qual terminal veio a captura.
pub fn anexar(tarefa: i64, origem: &str, agente: Option<i64>, png: &[u8]) -> Result<Anexo, String> {
    let agente = agente.map(|a| format!("&agente={a}")).unwrap_or_default();
    let (status, corpo) = canal::pedir_bytes("POST", &format!("/v1/tarefas/{tarefa}/anexos?origem={origem}{agente}"), "image/png", png)?;
    resposta_anexo(status, &corpo)
}

fn resposta_anexo(status: u16, corpo: &[u8]) -> Result<Anexo, String> {
    let corpo = String::from_utf8_lossy(corpo);
    if !(200..300).contains(&status) {
        return Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status)));
    }
    serde_json::from_str(&corpo).map_err(|e| inesperada("/v1/tarefas/anexos", e))
}

/// Formatos que dá para anexar na apresentação, pela extensão.
pub const FORMATOS_ANEXO: [&str; 7] = ["png", "jpg", "jpeg", "mp4", "webm", "mkv", "mov"];
/// Maior vídeo aceito pelo núcleo.
pub const MAIOR_VIDEO: u64 = 512 << 20;

/// O tipo (Content-Type) de um arquivo pela extensão, e se é vídeo.
pub fn tipo_do_arquivo(caminho: &std::path::Path) -> Option<(&'static str, bool)> {
    let extensao = caminho.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extensao.as_str() {
        "png" => ("image/png", false),
        "jpg" | "jpeg" => ("image/jpeg", false),
        "mp4" => ("video/mp4", true),
        "webm" => ("video/webm", true),
        "mkv" => ("video/x-matroska", true),
        "mov" => ("video/quicktime", true),
        _ => return None,
    })
}

/// Codifica um valor para ir na URL (o nome de um arquivo, com espaço ou acento).
pub fn codificar_url(valor: &str) -> String {
    let mut saida = String::with_capacity(valor.len());
    for b in valor.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => saida.push(b as char),
            _ => saida.push_str(&format!("%{b:02X}")),
        }
    }
    saida
}

/// Anexa uma foto ou um vídeo do disco à tarefa, enviado direto do arquivo.
/// `progresso` recebe os bytes enviados e o total.
pub fn anexar_arquivo(tarefa: i64, arquivo: &std::path::Path, progresso: impl FnMut(u64, u64)) -> Result<Anexo, String> {
    let (tipo, video) = tipo_do_arquivo(arquivo).ok_or("formato não aceito")?;
    let nome = arquivo.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let nome = codificar_url(&nome.chars().take(200).collect::<String>());
    let caminho = if video { format!("/v1/tarefas/{tarefa}/videos?nome={nome}") } else { format!("/v1/tarefas/{tarefa}/anexos?origem=arquivo&nome={nome}") };
    let (status, corpo) = canal::pedir_arquivo("POST", &caminho, tipo, arquivo, progresso)?;
    resposta_anexo(status, &corpo)
}

/// Anexa uma imagem já em PNG (colada na apresentação).
pub fn anexar_png(tarefa: i64, png: &[u8]) -> Result<Anexo, String> {
    let (status, corpo) = canal::pedir_bytes("POST", &format!("/v1/tarefas/{tarefa}/anexos?origem=colagem"), "image/png", png)?;
    resposta_anexo(status, &corpo)
}

pub fn info_anexo(id: i64) -> Result<InfoAnexo, String> {
    chamar("GET", &format!("/v1/anexos/{id}/info"), None)
}

/// O histórico de mensagens do agente, da mais nova para a mais antiga.
pub fn mensagens(agente: i64) -> Result<Vec<MensagemGuardada>, String> {
    chamar("GET", &format!("/v1/agentes/{agente}/mensagens"), None)
}

#[derive(Deserialize)]
struct Guardada {
    guardada: bool,
}

/// Guarda o que foi mandado ao agente; diz se ficou no histórico (um texto
/// que parece ter senha ou chave não fica).
pub fn guardar_mensagem(agente: i64, texto: &str) -> Result<bool, String> {
    chamar::<Guardada>("POST", &format!("/v1/agentes/{agente}/mensagens"), Some(json!({ "texto": texto }))).map(|g| g.guardada)
}

pub fn limpar_mensagens(agente: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/agentes/{agente}/mensagens"), None).map(|_| ())
}

/// O deck da daily ou da sprint (`periodo` só na sprint).
pub fn apresentacao(perfil: i64, recorte: Recorte, periodo: Option<&PeriodoSprint>) -> Result<Deck, String> {
    let projeto = recorte.consulta();
    let caminho = match periodo {
        None => format!("/v1/perfis/{perfil}/apresentacao?tipo=daily{projeto}"),
        Some(p) => format!("/v1/perfis/{perfil}/apresentacao?tipo=sprint&{}{projeto}", consulta_periodo(p)),
    };
    chamar("GET", &caminho, None)
}

/// Resultado de gravar a nota com a versão lida.
#[derive(Clone, Debug, PartialEq)]
pub enum NotaGravada {
    /// Gravou; a versão nova.
    Ok(String),
    /// A nota mudou desde a versão lida (o agente complementou): o texto e a versão de agora.
    Mudou { texto: String, versao: String },
}

#[derive(Deserialize)]
struct NotaLida {
    #[serde(default)]
    atualizada_em: String,
}

#[derive(Deserialize)]
struct NotaMudou {
    #[serde(default)]
    texto: String,
    #[serde(default)]
    versao: String,
}

/// Grava a nota só se ela ainda está na `versao` lida ("" = não havia nota).
pub fn gravar_nota(tarefa: i64, tipo: &str, periodo: &str, texto: &str, versao: &str) -> Result<NotaGravada, String> {
    let corpo = json!({ "tipo": tipo, "periodo": periodo, "texto": texto, "versao": versao }).to_string();
    let (status, resposta) = canal::pedir_com_corpo("PUT", &format!("/v1/tarefas/{tarefa}/notas"), Some(&corpo))?;
    match status {
        200 => Ok(NotaGravada::Ok(serde_json::from_str::<NotaLida>(&resposta).map(|n| n.atualizada_em).unwrap_or_default())),
        409 => serde_json::from_str::<NotaMudou>(&resposta)
            .map(|m| NotaGravada::Mudou { texto: m.texto, versao: m.versao })
            .map_err(|e| inesperada("/v1/tarefas/notas", e)),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// Tira a tarefa da daily do `dia` (AAAA-MM-DD) ou, com `fora` falso, traz
/// de volta. A sprint e a linha do tempo não mudam.
/// A ordem da pauta de uma reunião (tipo daily ou sprint; chave é a
/// chave_nota do deck).
pub fn ordenar_pauta(perfil: i64, tipo: &str, chave: &str, ordem: &[i64]) -> Result<(), String> {
    let corpo = json!({ "tipo": tipo, "chave": chave, "ordem": ordem }).to_string();
    let (status, resposta) = canal::pedir_com_corpo("PUT", &format!("/v1/perfis/{perfil}/pauta"), Some(&corpo))?;
    match status {
        204 => Ok(()),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// Marca (ou desmarca) a tarefa como apresentada na reunião.
pub fn marcar_apresentada(perfil: i64, tipo: &str, chave: &str, tarefa: i64, apresentada: bool) -> Result<(), String> {
    let corpo = json!({ "tipo": tipo, "chave": chave, "apresentada": apresentada }).to_string();
    let (status, resposta) = canal::pedir_com_corpo("PUT", &format!("/v1/perfis/{perfil}/pauta/{tarefa}"), Some(&corpo))?;
    match status {
        204 => Ok(()),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// "Daily apresentada": fecha a daily do dia; a próxima começa dali.
pub fn fechar_daily(perfil: i64, dia: &str) -> Result<(), String> {
    let corpo = json!({ "dia": dia }).to_string();
    let (status, resposta) = canal::pedir_com_corpo("POST", &format!("/v1/perfis/{perfil}/daily/apresentada"), Some(&corpo))?;
    match status {
        200 => Ok(()),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

pub fn tirar_da_daily(tarefa: i64, dia: &str, fora: bool) -> Result<(), String> {
    let corpo = json!({ "dia": dia, "fora": fora }).to_string();
    let (status, resposta) = canal::pedir_com_corpo("PUT", &format!("/v1/tarefas/{tarefa}/daily"), Some(&corpo))?;
    match status {
        204 => Ok(()),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

// Play: configurações de execução dos projetos

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Variavel {
    pub nome: String,
    pub valor: String,
}

/// O que se escreve numa configuração de execução.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct CamposComando {
    pub nome: String,
    pub comando: String,
    #[serde(default)]
    pub pasta: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub ambiente: Vec<Variavel>,
}

/// Como terminou a última execução.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct FimExecucao {
    #[serde(default)]
    pub codigo: i32,
    #[serde(default)]
    pub parada: bool,
    #[serde(default)]
    pub hora: String,
}

/// Uma configuração de execução e o estado dela agora.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Comando {
    pub id: i64,
    pub projeto_id: i64,
    #[serde(flatten)]
    pub campos: CamposComando,
    #[serde(default)]
    pub origem: String,
    /// Proposta por um agente e ainda não aceita: não roda até você aceitar.
    #[serde(default)]
    pub proposta: bool,
    #[serde(default)]
    pub proposta_por: String,
    /// O nome do projeto, na lista por workspace.
    #[serde(default)]
    pub projeto_nome: String,
    #[serde(default)]
    pub rodando: bool,
    #[serde(default)]
    pub desde: String,
    #[serde(default)]
    pub onde: String,
    /// A tarefa em cuja pasta rodou pela última vez (0: a do projeto).
    #[serde(default)]
    pub tarefa_id: i64,
    #[serde(default)]
    pub fim: Option<FimExecucao>,
}

/// Uma configuração achada no IntelliJ ou nos arquivos do projeto.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Sugestao {
    #[serde(flatten)]
    pub campos: CamposComando,
    #[serde(default)]
    pub origem: String,
    #[serde(default)]
    pub fonte: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Sugestoes {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub sugestoes: Vec<Sugestao>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub nao_suportadas: Vec<String>,
}

pub fn comandos(projeto: i64) -> Result<Vec<Comando>, String> {
    chamar::<Option<Vec<Comando>>>("GET", &format!("/v1/projetos/{projeto}/comandos"), None).map(Option::unwrap_or_default)
}

/// Faz valer a proposta de um agente.
pub fn aceitar_comando(id: i64) -> Result<Comando, String> {
    chamar("POST", &format!("/v1/comandos/{id}/aceitar"), None)
}

pub fn sugestoes_de_comandos(projeto: i64) -> Result<Sugestoes, String> {
    chamar("GET", &format!("/v1/projetos/{projeto}/comandos/sugestoes"), None)
}

pub fn criar_comando(projeto: i64, campos: &CamposComando, origem: &str) -> Result<Comando, String> {
    let mut corpo = serde_json::to_value(campos).map_err(|e| e.to_string())?;
    corpo["origem"] = json!(origem);
    chamar("POST", &format!("/v1/projetos/{projeto}/comandos"), Some(corpo))
}

pub fn editar_comando(id: i64, campos: &CamposComando) -> Result<Comando, String> {
    chamar("PATCH", &format!("/v1/comandos/{id}"), Some(serde_json::to_value(campos).map_err(|e| e.to_string())?))
}

fn sem_conteudo(metodo: &str, caminho: &str, corpo: Option<serde_json::Value>) -> Result<(), String> {
    let corpo = corpo.map(|c| c.to_string());
    let (status, resposta) = canal::pedir_com_corpo(metodo, caminho, corpo.as_deref())?;
    match status {
        200..300 => Ok(()),
        _ => Err(serde_json::from_str::<Erro>(&resposta).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

pub fn remover_comando(id: i64) -> Result<(), String> {
    sem_conteudo("DELETE", &format!("/v1/comandos/{id}"), None)
}

/// Roda a configuração (na pasta da `tarefa`, ou na do projeto com 0), no
/// tamanho do terminal; rodar de novo para a execução anterior.
pub fn rodar_comando(id: i64, tarefa: i64, tamanho: Option<(u16, u16)>) -> Result<Comando, String> {
    let (cols, rows) = tamanho.unwrap_or((0, 0));
    chamar("POST", &format!("/v1/comandos/{id}/rodar"), Some(json!({ "tarefa_id": tarefa, "cols": cols, "rows": rows })))
}

pub fn parar_comando(id: i64) -> Result<(), String> {
    sem_conteudo("POST", &format!("/v1/comandos/{id}/parar"), None)
}

// Pedidos ao agente

pub fn destino_do_pedido(tarefa: i64) -> Result<Destino, String> {
    chamar("GET", &format!("/v1/tarefas/{tarefa}/pedidos/destino"), None)
}

/// Põe o pedido na fila do agente da tarefa (o núcleo escolhe, inicia ou cria o agente).
pub fn criar_pedido(tarefa: i64, texto: &str, tipo: &str, periodo: &str) -> Result<Pedido, String> {
    let mut corpo = tamanho();
    corpo["texto"] = json!(texto);
    corpo["tipo"] = json!(tipo);
    corpo["periodo"] = json!(periodo);
    chamar::<PedidoCriado>("POST", &format!("/v1/tarefas/{tarefa}/pedidos"), Some(corpo)).map(|c| c.pedido)
}

pub fn cancelar_pedido(pedido: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/pedidos/{pedido}"), None).map(|_| ())
}

// Navegador da tarefa

pub fn info_navegador() -> Result<InfoNavegador, String> {
    chamar("GET", "/v1/navegador", None)
}

/// Abre (ou traz para frente) o navegador da tarefa na geometria dada; com
/// `url`, vai para o endereço.
pub fn abrir_navegador(tarefa: i64, url: &str, geometria: Option<[i32; 4]>) -> Result<(), String> {
    let mut corpo = json!({ "url": url });
    if let Some([x, y, largura, altura]) = geometria {
        corpo["x"] = json!(x);
        corpo["y"] = json!(y);
        corpo["largura"] = json!(largura);
        corpo["altura"] = json!(altura);
    }
    chamar::<serde_json::Value>("POST", &format!("/v1/tarefas/{tarefa}/navegador"), Some(corpo)).map(|_| ())
}

/// Avisa o núcleo que a tela passou (ou deixou de) mostrar algo que pode
/// estar compartilhado (apresentação, Daily, Sprint): o navegador que o
/// agente abrir não cobre a tela. A geometria é onde ele abre quando o usuário pede.
pub fn apresentando(perfil: i64, ativo: bool, geometria: Option<[i32; 4]>) -> Result<(), String> {
    let mut corpo = json!({ "ativo": ativo });
    if let Some([x, y, largura, altura]) = geometria {
        corpo["geometria"] = json!({ "x": x, "y": y, "largura": largura, "altura": altura });
    }
    chamar::<serde_json::Value>("PUT", &format!("/v1/perfis/{perfil}/apresentando"), Some(corpo)).map(|_| ())
}

pub fn fechar_navegador(tarefa: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/tarefas/{tarefa}/navegador"), None).map(|_| ())
}

#[derive(Deserialize)]
struct Id {
    id: i64,
}

/// Captura o navegador da tarefa e anexa; devolve o id do anexo.
pub fn capturar_navegador(tarefa: i64) -> Result<i64, String> {
    chamar::<Id>("POST", &format!("/v1/tarefas/{tarefa}/navegador/captura"), None).map(|i| i.id)
}

// Arquivos da tarefa (só leitura)

/// De onde os arquivos vêm: a pasta de uma tarefa (a cópia dela ou a do
/// projeto, conforme a tarefa) ou a pasta de um projeto inteiro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origem {
    Tarefa(i64),
    Projeto(i64),
}

impl Origem {
    fn rota(self) -> String {
        match self {
            Origem::Tarefa(id) => format!("/v1/tarefas/{id}"),
            Origem::Projeto(id) => format!("/v1/projetos/{id}"),
        }
    }
}

pub fn arquivos(origem: Origem, caminho: &str) -> Result<ListaArquivos, String> {
    chamar("GET", &format!("{}/arquivos?caminho={}", origem.rota(), codificar_url(caminho)), None)
}

pub fn ver_arquivo(origem: Origem, caminho: &str, mostrar: bool) -> Result<Previa, String> {
    let mostrar = if mostrar { "&mostrar=1" } else { "" };
    chamar("GET", &format!("{}/arquivo?caminho={}{mostrar}", origem.rota(), codificar_url(caminho)), None)
}

/// Um arquivo achado pela busca por nome.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Nome {
    pub caminho: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BuscaNome {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub arquivos: Vec<Nome>,
    #[serde(default)]
    pub mais: bool,
}

/// Uma linha achada pela busca por texto, com o trecho já cortado pelo núcleo.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Achado {
    pub caminho: String,
    pub linha: usize,
    pub texto: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BuscaTexto {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub achados: Vec<Achado>,
    #[serde(default)]
    pub mais: bool,
}

/// Um arquivo diferente da branch base: A (novo), M (mudou) ou D (apagado).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Mudanca {
    pub caminho: String,
    pub estado: String,
    #[serde(default)]
    pub mais: usize,
    #[serde(default)]
    pub menos: usize,
    #[serde(default)]
    pub binario: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Mudancas {
    pub base: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub arquivos: Vec<Mudanca>,
    #[serde(default)]
    pub mais: bool,
}

/// Uma linha do diff: "trecho", "igual", "mais" ou "menos", com os números
/// de antes e depois (0 quando não tem).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct LinhaDiff {
    pub tipo: String,
    #[serde(default)]
    pub antiga: usize,
    #[serde(default)]
    pub nova: usize,
    #[serde(default)]
    pub texto: String,
}

/// O diff de um arquivo: "diff", "binario", "sensivel" ou "igual".
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Diferenca {
    pub tipo: String,
    pub base: String,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub linhas: Vec<LinhaDiff>,
    #[serde(default)]
    pub cortado: bool,
    #[serde(default)]
    pub caminho_absoluto: String,
}

/// O que o agente (ou você) escreveu por último sobre a tarefa.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Descricao {
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub autor: String,
    /// O momento no fuso local, "16/10 às 14:58".
    #[serde(default)]
    pub quando: String,
}

pub fn buscar_nome(origem: Origem, termo: &str) -> Result<BuscaNome, String> {
    chamar("GET", &format!("{}/arquivos/busca?termo={}", origem.rota(), codificar_url(termo)), None)
}

pub fn buscar_texto(origem: Origem, termo: &str, maiusculas: bool) -> Result<BuscaTexto, String> {
    let m = if maiusculas { "&maiusculas=1" } else { "" };
    chamar("GET", &format!("{}/arquivos/texto?termo={}{m}", origem.rota(), codificar_url(termo)), None)
}

pub fn mudancas(origem: Origem) -> Result<Mudancas, String> {
    chamar("GET", &format!("{}/mudancas", origem.rota()), None)
}

pub fn ver_mudanca(origem: Origem, caminho: &str, mostrar: bool) -> Result<Diferenca, String> {
    let mostrar = if mostrar { "&mostrar=1" } else { "" };
    chamar("GET", &format!("{}/mudancas/arquivo?caminho={}{mostrar}", origem.rota(), codificar_url(caminho)), None)
}

pub fn descricao(tarefa: i64) -> Result<Descricao, String> {
    chamar("GET", &format!("/v1/tarefas/{tarefa}/descricao"), None)
}

/// Os checks do PR, resumidos: "ok", "falhou", "rodando" ou vazio sem checks.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Checks {
    #[serde(default)]
    pub resumo: String,
    #[serde(default)]
    pub ok: usize,
    #[serde(default)]
    pub falhou: usize,
    #[serde(default)]
    pub rodando: usize,
    #[serde(default)]
    pub total: usize,
}

/// O PR da branch da tarefa no GitHub (pelo gh).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct PullRequest {
    #[serde(default)]
    pub numero: i64,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub titulo: String,
    /// aberto, rascunho, incorporado ou fechado.
    #[serde(default)]
    pub estado: String,
    #[serde(default)]
    pub checks: Checks,
}

/// A branch da tarefa no GitHub: se foi enviada, o PR e os checks.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Github {
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub base: String,
    /// Se há um remoto origin (sem ele, nada a enviar).
    #[serde(default)]
    pub origin: bool,
    /// "dono/repo"; vazio com o origin fora do GitHub.
    #[serde(default)]
    pub repositorio: String,
    #[serde(default)]
    pub enviada: bool,
    #[serde(default)]
    pub a_enviar: usize,
    #[serde(default)]
    pub comparar: String,
    #[serde(default)]
    pub pulls: String,
    #[serde(default)]
    pub gh: bool,
    #[serde(default)]
    pub pr: Option<PullRequest>,
    #[serde(default)]
    pub aviso: String,
}

pub fn github(tarefa: i64) -> Result<Github, String> {
    chamar_ate("GET", &format!("/v1/tarefas/{tarefa}/github"), None, std::time::Duration::from_secs(30))
}

/// Manda a branch da tarefa ao origin (pode levar um tempo) e traz a situação nova.
pub fn enviar_ao_github(tarefa: i64) -> Result<Github, String> {
    chamar_ate("POST", &format!("/v1/tarefas/{tarefa}/github/enviar"), None, std::time::Duration::from_secs(120))
}

/// A linha do tempo de uma tarefa (a aba da tarefa).
pub fn linha_da_tarefa(perfil: i64, tarefa: i64, antes: i64) -> Result<PaginaLinha, String> {
    let mut caminho = format!("/v1/perfis/{perfil}/linha-do-tempo?limite=200&tarefa={tarefa}");
    if antes > 0 {
        caminho += &format!("&antes={antes}");
    }
    chamar("GET", &caminho, None)
}

/// A imagem do arquivo, como PNG reduzido pelo núcleo.
pub fn imagem_do_arquivo(origem: Origem, caminho: &str) -> Result<Vec<u8>, String> {
    match canal::pedir_bytes("GET", &format!("{}/arquivo/imagem?caminho={}", origem.rota(), codificar_url(caminho)), "application/json", &[])? {
        (200, corpo) => Ok(corpo),
        (status, corpo) => Err(serde_json::from_slice::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// O PNG de um diagrama (mermaid, plantuml ou drawio), desenhado pelo
/// núcleo no `tema` ("escuro" ou "claro"). O PNG vem em dobro.
pub fn desenhar_diagrama(lingua: &str, texto: &str, tema: &str, largura: u32) -> Result<Vec<u8>, String> {
    let corpo = serde_json::to_vec(&json!({ "lingua": lingua, "texto": texto, "tema": tema, "largura": largura })).map_err(|e| e.to_string())?;
    match canal::pedir_bytes("POST", "/v1/diagramas", "application/json", &corpo)? {
        (200, corpo) => Ok(corpo),
        (status, corpo) => Err(serde_json::from_slice::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// Uma página HTML que um agente publicou na tarefa.
#[derive(Clone, Debug, Deserialize)]
pub struct Pagina {
    pub id: i64,
    pub titulo: String,
    #[serde(default)]
    pub bytes: usize,
    #[serde(default)]
    pub criado_em: String,
    /// A imagem dela que foi para a daily (0: ainda não foi).
    #[serde(default)]
    pub anexo_id: i64,
}

pub fn paginas(tarefa: i64) -> Result<Vec<Pagina>, String> {
    chamar("GET", &format!("/v1/tarefas/{tarefa}/paginas"), None)
}

/// O PNG da página na `largura` (pixels da tela) e na `escala` da tela.
pub fn imagem_da_pagina(id: i64, largura: u32, escala: f32) -> Result<Vec<u8>, String> {
    match canal::pedir_bytes("GET", &format!("/v1/paginas/{id}/imagem?largura={largura}&escala={escala:.2}"), "application/json", &[])? {
        (200, corpo) => Ok(corpo),
        (status, corpo) => Err(serde_json::from_slice::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// O HTML da página (para abrir no navegador).
pub fn html_da_pagina(id: i64) -> Result<Vec<u8>, String> {
    match canal::pedir_bytes("GET", &format!("/v1/paginas/{id}/html"), "application/json", &[])? {
        (200, corpo) => Ok(corpo),
        (status, corpo) => Err(serde_json::from_slice::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// Tira a página da daily (o anexo dela sai).
pub fn tirar_pagina_da_daily(id: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/paginas/{id}/daily"), None).map(|_| ())
}

/// Guarda se a seção da página fica fechada no slide.
pub fn fechar_pagina(id: i64, fechada: bool) -> Result<(), String> {
    chamar::<Ok>("PATCH", &format!("/v1/paginas/{id}"), Some(json!({ "fechada": fechada }))).map(|_| ())
}

/// Leva a página para a daily (vira um anexo-imagem da tarefa). Devolve o anexo.
pub fn pagina_para_daily(id: i64) -> Result<i64, String> {
    #[derive(Deserialize)]
    struct R {
        anexo: i64,
    }
    chamar_ate::<R>("POST", &format!("/v1/paginas/{id}/daily"), None, std::time::Duration::from_secs(60)).map(|r| r.anexo)
}

pub fn remover_pagina(id: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/paginas/{id}"), None).map(|_| ())
}

/// O PNG de um anexo.
pub fn ler_anexo(id: i64) -> Result<Vec<u8>, String> {
    match canal::pedir_bytes("GET", &format!("/v1/anexos/{id}"), "application/json", &[])? {
        (200, corpo) => Ok(corpo),
        (status, _) => Err(format!("erro {status} do núcleo")),
    }
}

pub fn remover_anexo(id: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/anexos/{id}"), None).map(|_| ())
}

pub fn definir_contas(perfil: i64, contas: &[Conta]) -> Result<(), String> {
    let corpo = serde_json::to_value(contas).map_err(|e| e.to_string())?;
    chamar::<Ok>("PUT", &format!("/v1/perfis/{perfil}/contas"), Some(corpo)).map(|_| ())
}

pub fn workspaces(perfil: i64) -> Result<Vec<Workspace>, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/workspaces"), None)
}

pub fn criar_workspace(perfil: i64, nome: &str) -> Result<Workspace, String> {
    chamar("POST", &format!("/v1/perfis/{perfil}/workspaces"), Some(json!({ "nome": nome })))
}

pub fn renomear_workspace(id: i64, nome: &str) -> Result<Workspace, String> {
    chamar("PATCH", &format!("/v1/workspaces/{id}"), Some(json!({ "nome": nome })))
}

pub fn conhecimento_automatico(id: i64, ligado: bool) -> Result<Workspace, String> {
    chamar("PATCH", &format!("/v1/workspaces/{id}"), Some(json!({ "conhecimento_auto": ligado })))
}

/// Os formatos de imagem que o núcleo aceita para o workspace.
pub const FORMATOS_ICONE: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// A imagem do disco como fica no workspace: o núcleo corta o meio e reduz
/// (a tela só lê PNG).
pub fn previa_icone(arquivo: &std::path::Path) -> Result<Vec<u8>, String> {
    match canal::pedir_arquivo("POST", "/v1/icone/previa", "application/octet-stream", arquivo, |_, _| {})? {
        (200, corpo) => Ok(corpo),
        (status, corpo) => Err(serde_json::from_slice::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

/// Grava a imagem já reduzida pela prévia.
pub fn trocar_icone(id: i64, png: &[u8]) -> Result<Workspace, String> {
    let (status, corpo) = canal::pedir_bytes("PUT", &format!("/v1/workspaces/{id}/icone"), "image/png", png)?;
    let corpo = String::from_utf8_lossy(&corpo);
    if !(200..300).contains(&status) {
        return Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status)));
    }
    serde_json::from_str(&corpo).map_err(|e| inesperada("/v1/workspaces/icone", e))
}

pub fn tirar_icone(id: i64) -> Result<Workspace, String> {
    chamar("DELETE", &format!("/v1/workspaces/{id}/icone"), None)
}

/// O PNG pequeno do workspace.
pub fn ler_icone(id: i64) -> Result<Vec<u8>, String> {
    match canal::pedir_bytes("GET", &format!("/v1/workspaces/{id}/icone"), "application/json", &[])? {
        (200, corpo) => Ok(corpo),
        (status, _) => Err(format!("erro {status} do núcleo")),
    }
}

/// Uma nota da base de conhecimento: do workspace (`projeto_id` 0) ou de um
/// projeto. A de um agente chega "sugerida"; `substitui` é a nota que ela muda.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Conhecimento {
    pub id: i64,
    pub workspace_id: i64,
    pub projeto_id: i64,
    pub titulo: String,
    pub texto: String,
    pub origem: String,
    pub estado: String,
    #[serde(default)]
    pub substitui: i64,
    #[serde(default)]
    pub atualizada_em: String,
    #[serde(default)]
    pub arquivos: Vec<ArquivoConhecimento>,
}

/// Um arquivo guardado com a nota; o agente recebe o caminho.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ArquivoConhecimento {
    pub id: i64,
    pub nome: String,
    pub bytes: i64,
    #[serde(default)]
    pub caminho: String,
}

/// O tamanho máximo de um arquivo de nota (o mesmo do núcleo).
pub const MAX_ARQUIVO_CONHECIMENTO: u64 = 25 << 20;

/// Manda o arquivo do disco para a nota, com o nome que ele tem.
pub fn anexar_ao_conhecimento(nota: i64, caminho: &std::path::Path) -> Result<(), String> {
    let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tamanho = std::fs::metadata(caminho).map_err(|e| format!("Não consegui ler {nome}: {e}"))?.len();
    if tamanho > MAX_ARQUIVO_CONHECIMENTO {
        return Err(format!("{nome} passa de {} MB", MAX_ARQUIVO_CONHECIMENTO >> 20));
    }
    // Direto do disco, em partes: o arquivo não passa inteiro pela memória.
    let (status, corpo) = canal::pedir_arquivo(
        "POST",
        &format!("/v1/conhecimento/{nota}/arquivos?nome={}", codificar_url(&nome)),
        "application/octet-stream",
        caminho,
        |_, _| {},
    )?;
    if !(200..300).contains(&status) {
        let corpo = String::from_utf8_lossy(&corpo);
        return Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status)));
    }
    Ok(())
}

pub fn remover_arquivo_conhecimento(id: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/conhecimento/arquivos/{id}"), None).map(|_| ())
}

impl Conhecimento {
    pub fn sugerida(&self) -> bool {
        self.estado == "sugerida"
    }
}

pub fn conhecimento(workspace: i64) -> Result<Vec<Conhecimento>, String> {
    chamar("GET", &format!("/v1/workspaces/{workspace}/conhecimento"), None)
}

pub fn criar_conhecimento(workspace: i64, projeto: i64, titulo: &str, texto: &str) -> Result<Conhecimento, String> {
    chamar("POST", &format!("/v1/workspaces/{workspace}/conhecimento"), Some(json!({ "projeto_id": projeto, "titulo": titulo, "texto": texto })))
}

pub fn editar_conhecimento(id: i64, titulo: &str, texto: &str) -> Result<Conhecimento, String> {
    chamar("PATCH", &format!("/v1/conhecimento/{id}"), Some(json!({ "titulo": titulo, "texto": texto })))
}

pub fn aprovar_conhecimento(id: i64) -> Result<Conhecimento, String> {
    chamar("POST", &format!("/v1/conhecimento/{id}/aprovar"), None)
}

pub fn remover_conhecimento(id: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/conhecimento/{id}"), None).map(|_| ())
}

pub fn criar_projeto(workspace: i64, nome: &str, caminho: &str) -> Result<Projeto, String> {
    chamar("POST", &format!("/v1/workspaces/{workspace}/projetos"), Some(json!({ "nome": nome, "caminho": caminho })))
}

pub fn remover_projeto(projeto: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/projetos/{projeto}"), None).map(|_| ())
}

/// O que voltou de apagar um workspace: onde ficou a cópia do banco.
#[derive(serde::Deserialize)]
pub struct WorkspaceApagado {
    #[serde(default)]
    pub backup: String,
}

/// Apaga o workspace inteiro (os projetos, as tarefas, a lousa, a base e as
/// rotinas). O núcleo recusa com agente rodando e guarda uma cópia do banco
/// antes; as pastas não são tocadas.
pub fn apagar_workspace(workspace: i64) -> Result<WorkspaceApagado, String> {
    chamar("DELETE", &format!("/v1/workspaces/{workspace}"), None)
}

pub fn branches(projeto: i64) -> Result<Vec<String>, String> {
    chamar("GET", &format!("/v1/projetos/{projeto}/branches"), None)
}

pub fn criar_tarefa(projeto: i64, t: &NovaTarefa) -> Result<Tarefa, String> {
    let local = if t.copia { "copia" } else { "pasta" };
    chamar(
        "POST",
        &format!("/v1/projetos/{projeto}/tarefas"),
        Some(
            json!({ "titulo": t.titulo, "branch": t.branch, "local": local, "nova": t.nova, "base": t.base, "tipo": if t.tipo.is_empty() { "tarefa" } else { t.tipo } }),
        ),
    )
}

/// Uma conversa solta vira tarefa do quadro (o caminho de volta não existe).
pub fn virar_tarefa(tarefa: i64) -> Result<Tarefa, String> {
    chamar("PATCH", &format!("/v1/tarefas/{tarefa}"), Some(json!({ "tipo": "tarefa" })))
}

pub fn mover_tarefa(tarefa: i64, coluna: &str) -> Result<Tarefa, String> {
    chamar("PATCH", &format!("/v1/tarefas/{tarefa}"), Some(json!({ "coluna": coluna })))
}

/// A tarefa muda de projeto (do mesmo perfil): notas, lousa, anexos e
/// histórico vão junto; a branch só segue se existir no destino.
pub fn transferir_tarefa(tarefa: i64, projeto: i64) -> Result<Tarefa, String> {
    chamar("PUT", &format!("/v1/tarefas/{tarefa}/projeto"), Some(json!({ "projeto": projeto })))
}

/// O título da tarefa, em todo lugar (quadro, daily, sprint e histórico).
pub fn renomear_tarefa(tarefa: i64, titulo: &str) -> Result<Tarefa, String> {
    chamar("PATCH", &format!("/v1/tarefas/{tarefa}"), Some(json!({ "titulo": titulo })))
}

pub fn remover_tarefa(tarefa: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/tarefas/{tarefa}"), None).map(|_| ())
}

pub fn contas(perfil: i64) -> Result<Vec<Conta>, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/contas"), None)
}

/// Cria o agente e abre o terminal dele. `sessao` retoma uma conversa do Claude Code.
/// O terminal do agente nasce do tamanho do terminal em foco na tela, se ela já sabe.
fn tamanho() -> serde_json::Value {
    match crate::terminal::tamanho_em_foco() {
        Some((cols, rows)) => json!({ "cols": cols, "rows": rows }),
        None => json!({}),
    }
}

pub fn criar_agente(tarefa: i64, ferramenta: &str, papel: &str, sessao: &str) -> Result<Agente, String> {
    let mut corpo = tamanho();
    corpo["ferramenta"] = json!(ferramenta);
    corpo["papel"] = json!(papel);
    corpo["sessao"] = json!(sessao);
    chamar("POST", &format!("/v1/tarefas/{tarefa}/agentes"), Some(corpo))
}

/// As últimas linhas do terminal de um agente, como texto, e o estado dele.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TextoAgente {
    #[serde(default)]
    pub linhas: Vec<String>,
    #[serde(default)]
    pub rodando: bool,
}

/// Uma mensagem da conversa guardada pelo Claude Code.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct MensagemSessao {
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub nome: String,
    #[serde(default)]
    pub argumento: String,
    #[serde(default)]
    pub hora: String,
}

/// A conversa do agente lida do arquivo da sessão; `sessao` falso quando
/// não há arquivo (a tela fica com o terminal).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ConversaSessao {
    #[serde(default)]
    pub sessao: bool,
    #[serde(default)]
    pub mensagens: Vec<MensagemSessao>,
}

/// As últimas `maximo` mensagens da conversa do agente.
pub fn conversa_do_agente(agente: i64, maximo: usize) -> Result<ConversaSessao, String> {
    chamar("GET", &format!("/v1/agentes/{agente}/conversa?max={maximo}"), None)
}

/// O último plano que o agente escreveu na conversa, em markdown; `tem`
/// falso quando não há um. `quando`: a hora em que mudou ("09:11").
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct PlanoAgente {
    pub tem: bool,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub quando: String,
    #[serde(default)]
    pub cortado: bool,
    /// Quantas vezes a conversa apresentou um plano: quando anda, a tela o abre.
    #[serde(default)]
    pub vez: u32,
}

pub fn plano_do_agente(agente: i64) -> Result<PlanoAgente, String> {
    chamar("GET", &format!("/v1/agentes/{agente}/plano"), None)
}

/// Um agente que o Claude Code abriu dentro da conversa. `inicio` e `ultima`
/// (a última coisa que ele fez) em segundos Unix.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Subagente {
    pub id: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub descricao: String,
    /// "rodando", "terminou", "parou" ou "erro".
    pub estado: String,
    #[serde(default)]
    pub inicio: i64,
    #[serde(default)]
    pub ultima: i64,
    #[serde(default)]
    pub passo: Option<MensagemSessao>,
    #[serde(default)]
    pub ferramentas: u32,
}

impl Subagente {
    pub fn rodando(&self) -> bool {
        self.estado == "rodando"
    }
}

pub fn subagentes_do_agente(agente: i64) -> Result<Vec<Subagente>, String> {
    #[derive(Deserialize)]
    struct Lista {
        subagentes: Vec<Subagente>,
    }
    chamar::<Lista>("GET", &format!("/v1/agentes/{agente}/subagentes"), None).map(|l| l.subagentes)
}

/// As últimas `maximo` mensagens da conversa de um subagente.
pub fn conversa_do_subagente(agente: i64, subagente: &str, maximo: usize) -> Result<Vec<MensagemSessao>, String> {
    #[derive(Deserialize)]
    struct Conversa {
        mensagens: Vec<MensagemSessao>,
    }
    chamar::<Conversa>("GET", &format!("/v1/agentes/{agente}/subagentes/{subagente}?max={maximo}"), None).map(|c| c.mensagens)
}

/// As últimas `linhas` do terminal do agente (o núcleo guarda até 200).
pub fn texto_do_agente(agente: i64, linhas: usize) -> Result<TextoAgente, String> {
    chamar("GET", &format!("/v1/agentes/{agente}/texto?linhas={linhas}"), None)
}

/// Escreve no terminal do agente: com `enter`, uma mensagem; sem, só as
/// teclas (um "1" escolhe a opção 1).
pub fn entrada_do_agente(agente: i64, texto: &str, enter: bool) -> Result<(), String> {
    chamar::<serde_json::Value>("POST", &format!("/v1/agentes/{agente}/entrada"), Some(json!({ "texto": texto, "enter": enter }))).map(|_| ())
}

pub fn iniciar_agente(agente: i64) -> Result<Agente, String> {
    chamar("POST", &format!("/v1/agentes/{agente}/iniciar"), Some(tamanho()))
}

/// Encerra o programa do agente, mas guarda o agente (parado) na tarefa:
/// `iniciar_agente` liga de novo.
pub fn parar_agente(agente: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("POST", &format!("/v1/agentes/{agente}/parar"), None).map(|_| ())
}

pub fn remover_agente(agente: i64) -> Result<(), String> {
    chamar::<Ok>("DELETE", &format!("/v1/agentes/{agente}"), None).map(|_| ())
}

pub fn sessoes(tarefa: i64) -> Result<Sessoes, String> {
    chamar("GET", &format!("/v1/tarefas/{tarefa}/sessoes"), None)
}

/// Desliga o núcleo, que encerra os agentes antes (como `colmeia-nucleo --encerrar`).
/// A versão nova da Colmeia, como o núcleo vê: "atualizada", "disponivel",
/// "baixando", "pronta", "reiniciando" ou "erro".
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct EstadoAtualizacao {
    pub estado: String,
    #[serde(default)]
    pub atual: String,
    #[serde(default)]
    pub versao: String,
    /// O que mudou, do CHANGELOG da versão.
    #[serde(default)]
    pub notas: String,
    /// Troca os programas sozinha; sem isso, leva à página da versão.
    #[serde(default)]
    pub instalavel: bool,
    #[serde(default)]
    pub pagina: String,
    #[serde(default)]
    pub baixados: i64,
    #[serde(default)]
    pub tamanho: i64,
    #[serde(default)]
    pub erro: String,
    /// Procurar ao abrir a Colmeia (vale para a instalação, não só o perfil).
    #[serde(default)]
    pub procurar: bool,
    /// Como foi a última troca, uma vez.
    #[serde(default)]
    pub aviso: String,
    /// Agentes e Play rodando, que reiniciar fecha.
    #[serde(default)]
    pub abertos: usize,
    /// Pedida para quando os agentes fecharem.
    #[serde(default)]
    pub ao_fechar: bool,
}

impl EstadoAtualizacao {
    /// Há algo para mostrar no trilho.
    pub fn tem_novidade(&self) -> bool {
        matches!(self.estado.as_str(), "disponivel" | "baixando" | "pronta" | "erro")
    }
}

/// O estado de agora, sem ir à rede (com quantos agentes estão rodando).
pub fn ver_atualizacao() -> Result<EstadoAtualizacao, String> {
    chamar("GET", "/v1/atualizacao", None)
}

/// Pede ao núcleo para olhar a versão mais nova; a resposta chega pelo evento.
pub fn procurar_atualizacao() -> Result<EstadoAtualizacao, String> {
    chamar("POST", "/v1/atualizacao/procurar", None)
}

/// `quando`: "agora" ou "ao_fechar" (quando não sobrar agente rodando).
pub fn instalar_atualizacao(quando: &str) -> Result<(), String> {
    match canal::pedir_com_corpo("POST", "/v1/atualizacao/instalar", Some(&json!({ "quando": quando }).to_string()))? {
        (202, _) => Ok(()),
        (status, corpo) => Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

pub fn cancelar_atualizacao() -> Result<(), String> {
    match canal::pedir_com_corpo("POST", "/v1/atualizacao/cancelar", None)? {
        (204, _) => Ok(()),
        (status, corpo) => Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

pub fn procurar_ao_abrir(ligado: bool) -> Result<(), String> {
    match canal::pedir_com_corpo("PUT", "/v1/atualizacao/opcoes", Some(&json!({ "procurar": ligado }).to_string()))? {
        (204, _) => Ok(()),
        (status, corpo) => Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

pub fn encerrar_nucleo() -> Result<(), String> {
    match canal::pedir_com_corpo("POST", "/v1/encerrar", None)? {
        (202, _) => Ok(()),
        (status, corpo) => Err(serde_json::from_str::<Erro>(&corpo).map(|e| e.erro).unwrap_or_else(|_| erro_sem_corpo(status))),
    }
}

// Bancos de dados

/// Uma conexão de banco do perfil (a senha nunca vem: só onde ela está).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ConexaoBanco {
    pub id: i64,
    #[serde(default)]
    pub pasta: String,
    pub nome: String,
    /// "postgres", "mysql", "sqlserver" ou "sqlite".
    pub tipo: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub porta: u16,
    #[serde(default)]
    pub usuario: String,
    #[serde(default)]
    pub banco: String,
    #[serde(default)]
    pub arquivo: String,
    /// "desligado", "preferir", "exigir" ou "verificar".
    #[serde(default)]
    pub ssl: String,
    #[serde(default)]
    pub ssl_ca: String,
    #[serde(default)]
    pub escrita: bool,
    #[serde(default)]
    pub agentes: bool,
    /// As consultas dos agentes rodam sem pedir, até você desmarcar.
    #[serde(default)]
    pub agentes_livre: bool,
    /// Os agentes também alteram dados (só com `escrita`).
    #[serde(default)]
    pub agentes_escrita: bool,
    /// Onde a senha está: "chaveiro", "memoria" ou "nenhuma".
    #[serde(default)]
    pub senha: String,
    /// A senha está à mão agora (sem ela, a tela pergunta ao conectar).
    #[serde(default)]
    pub senha_disponivel: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ListaConexoes {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub conexoes: Vec<ConexaoBanco>,
    #[serde(default)]
    pub chaveiro_disponivel: bool,
}

/// Os campos do diálogo de conexão.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct CamposConexao {
    pub pasta: String,
    pub nome: String,
    pub tipo: String,
    pub host: String,
    pub porta: u16,
    pub usuario: String,
    pub banco: String,
    pub arquivo: String,
    pub ssl: String,
    pub ssl_ca: String,
    pub escrita: bool,
    pub agentes: bool,
    pub agentes_livre: bool,
    pub agentes_escrita: bool,
}

/// O resultado do "Testar".
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Teste {
    pub ok: bool,
    #[serde(default)]
    pub ms: i64,
    #[serde(default)]
    pub servidor: String,
    #[serde(default)]
    pub tls: bool,
    #[serde(default)]
    pub erro: String,
    #[serde(default)]
    pub detalhe: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ColunaResultado {
    pub nome: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub numero: bool,
}

/// Uma página de resultado: cada célula é texto ou NULL.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Resultado {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub colunas: Vec<ColunaResultado>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub linhas: Vec<Vec<Option<String>>>,
    #[serde(default)]
    pub mais: bool,
    #[serde(default)]
    pub ms: i64,
    #[serde(default)]
    pub afetadas: Option<i64>,
    #[serde(default)]
    pub verbo: String,
    #[serde(default)]
    pub altera: bool,
}

/// O que deu errado numa chamada ao banco, já do jeito que a tela mostra.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroBanco {
    /// A conexão precisa da senha (sem chaveiro ou esquecida).
    Senha,
    /// A alteração precisa da sua confirmação: a instrução e o nonce.
    Confirmar(Confirmacao),
    Falhou(FalhaBanco),
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Confirmacao {
    pub verbo: String,
    pub sql: String,
    #[serde(default)]
    pub banco: String,
    #[serde(default)]
    pub sem_where: bool,
    pub confirmacao: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct FalhaBanco {
    #[serde(default)]
    pub erro: String,
    #[serde(default)]
    pub detalhe: String,
    #[serde(default)]
    pub linha: usize,
    #[serde(default)]
    pub tempo_esgotado: bool,
    #[serde(default)]
    pub cancelada: bool,
    #[serde(default)]
    pub somente_leitura: bool,
    #[serde(default)]
    pub varias: bool,
    #[serde(default)]
    pub fechada: bool,
    /// O servidor recusou usuário ou senha (senha trocada lá, ou conexão
    /// salva sem senha): a tela oferece trocar a senha.
    #[serde(default)]
    pub senha_recusada: bool,
    /// A mensagem é a do servidor de banco (a tela mostra em mono).
    #[serde(default)]
    pub do_servidor: bool,
}

impl ErroBanco {
    fn de(texto: String) -> ErroBanco {
        ErroBanco::Falhou(FalhaBanco { erro: texto, ..Default::default() })
    }

    /// O texto principal do erro.
    pub fn texto(&self) -> String {
        match self {
            ErroBanco::Senha => "Digite a senha da conexão.".into(),
            ErroBanco::Confirmar(c) => format!("{} precisa de confirmação.", c.verbo),
            ErroBanco::Falhou(f) => f.erro.clone(),
        }
    }
}

/// Chamada às rotas de banco: a resposta de erro vira `ErroBanco`.
fn chamar_banco<T: DeserializeOwned>(metodo: &str, caminho: &str, corpo: Option<serde_json::Value>, espera: u64) -> Result<T, ErroBanco> {
    let corpo = corpo.map(|c| c.to_string());
    let (status, resposta) = canal::pedir_com_corpo_ate(metodo, caminho, corpo.as_deref(), std::time::Duration::from_secs(espera)).map_err(ErroBanco::de)?;
    if (200..300).contains(&status) {
        return serde_json::from_str(&resposta).map_err(|e| ErroBanco::de(inesperada(caminho, e)));
    }
    let valor: serde_json::Value = serde_json::from_str(&resposta).unwrap_or_default();
    if status == 428 || valor["precisa_senha"] == true {
        return Err(ErroBanco::Senha);
    }
    if valor["precisa_confirmar"] == true
        && let Ok(c) = serde_json::from_value::<Confirmacao>(valor.clone())
    {
        return Err(ErroBanco::Confirmar(c));
    }
    match serde_json::from_value::<FalhaBanco>(valor) {
        Ok(f) if !f.erro.is_empty() => Err(ErroBanco::Falhou(f)),
        _ => Err(ErroBanco::de(format!("erro {status} do núcleo"))),
    }
}

pub fn conexoes(perfil: i64) -> Result<ListaConexoes, String> {
    chamar("GET", &format!("/v1/perfis/{perfil}/conexoes"), None)
}

fn corpo_conexao(campos: &CamposConexao, senha: Option<&str>, guardar: bool) -> serde_json::Value {
    let mut corpo = serde_json::to_value(campos).unwrap_or_default();
    if let Some(s) = senha {
        corpo["senha"] = json!(s);
    }
    corpo["guardar"] = json!(guardar);
    corpo
}

pub fn criar_conexao(perfil: i64, campos: &CamposConexao, senha: Option<&str>, guardar: bool) -> Result<ConexaoBanco, String> {
    chamar("POST", &format!("/v1/perfis/{perfil}/conexoes"), Some(corpo_conexao(campos, senha, guardar)))
}

pub fn editar_conexao(id: i64, campos: &CamposConexao, senha: Option<&str>, guardar: bool) -> Result<ConexaoBanco, String> {
    chamar("PATCH", &format!("/v1/conexoes/{id}"), Some(corpo_conexao(campos, senha, guardar)))
}

pub fn remover_conexao(id: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/conexoes/{id}"), None).map(|_| ())
}

#[derive(Deserialize)]
struct Onde {
    senha: String,
}

/// Guarda a senha (no chaveiro, se pedido e se houver) e diz onde ficou.
pub fn definir_senha(id: i64, senha: &str, guardar: bool) -> Result<String, String> {
    chamar::<Onde>("PUT", &format!("/v1/conexoes/{id}/senha"), Some(json!({ "senha": senha, "guardar": guardar }))).map(|o| o.senha)
}

pub fn esquecer_senha(id: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/conexoes/{id}/senha"), None).map(|_| ())
}

/// Testa os campos do diálogo (sem senha e com `conexao`, a senha salva).
pub fn testar_rascunho(perfil: i64, campos: &CamposConexao, senha: &str, conexao: i64) -> Result<Teste, String> {
    let mut corpo = serde_json::to_value(campos).unwrap_or_default();
    corpo["senha"] = json!(senha);
    corpo["conexao_id"] = json!(conexao);
    chamar_banco("POST", &format!("/v1/perfis/{perfil}/conexoes/testar"), Some(corpo), 40).map_err(|e| e.texto())
}

pub fn testar_conexao(id: i64) -> Result<Teste, ErroBanco> {
    chamar_banco("POST", &format!("/v1/conexoes/{id}/testar"), None, 40)
}

pub fn desconectar(id: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("POST", &format!("/v1/conexoes/{id}/desconectar"), None).map(|_| ())
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Nomes {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub nomes: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Objetos {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub tabelas: Vec<String>,
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    pub views: Vec<String>,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub cortado: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ColunaTabela {
    pub nome: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub pk: bool,
    #[serde(default)]
    pub fk: bool,
}

#[derive(Deserialize)]
struct Colunas {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    colunas: Vec<ColunaTabela>,
}

fn caminho_arvore(id: i64, nivel: &str, banco: &str, esquema: &str, objeto: &str) -> String {
    format!("/v1/conexoes/{id}/arvore?nivel={nivel}&banco={}&esquema={}&objeto={}", codificar_url(banco), codificar_url(esquema), codificar_url(objeto))
}

pub fn bancos_do_servidor(id: i64) -> Result<Nomes, ErroBanco> {
    chamar_banco("GET", &caminho_arvore(id, "bancos", "", "", ""), None, 70)
}

pub fn esquemas(id: i64, banco: &str) -> Result<Nomes, ErroBanco> {
    chamar_banco("GET", &caminho_arvore(id, "esquemas", banco, "", ""), None, 70)
}

pub fn objetos(id: i64, banco: &str, esquema: &str) -> Result<Objetos, ErroBanco> {
    chamar_banco("GET", &caminho_arvore(id, "objetos", banco, esquema, ""), None, 70)
}

pub fn colunas_da_tabela(id: i64, banco: &str, esquema: &str, objeto: &str) -> Result<Vec<ColunaTabela>, ErroBanco> {
    chamar_banco::<Colunas>("GET", &caminho_arvore(id, "colunas", banco, esquema, objeto), None, 70).map(|c| c.colunas)
}

#[derive(Deserialize)]
pub struct PreviaTabela {
    pub resultado: Resultado,
}

pub fn previa_tabela(id: i64, banco: &str, esquema: &str, objeto: &str) -> Result<PreviaTabela, ErroBanco> {
    chamar_banco("POST", &format!("/v1/conexoes/{id}/previa"), Some(json!({ "banco": banco, "esquema": esquema, "objeto": objeto })), 45)
}

/// Uma execução no console: espera até o tempo-limite (mais uma folga).
pub struct Execucao<'a> {
    pub ficha: &'a str,
    pub sql: &'a str,
    pub banco: &'a str,
    pub limite: u32,
    pub tempo_s: u32,
    pub confirmar: &'a str,
}

pub fn executar(id: i64, e: &Execucao) -> Result<Resultado, ErroBanco> {
    let corpo = json!({ "ficha": e.ficha, "sql": e.sql, "banco": e.banco, "limite": e.limite, "tempo_s": e.tempo_s, "confirmar": e.confirmar });
    chamar_banco("POST", &format!("/v1/conexoes/{id}/execucoes"), Some(corpo), e.tempo_s as u64 + 10)
}

pub fn carregar_mais(ficha: &str, limite: u32, tempo_s: u32) -> Result<Resultado, ErroBanco> {
    chamar_banco("GET", &format!("/v1/execucoes/{}/mais?limite={limite}", codificar_url(ficha)), None, tempo_s as u64 + 10)
}

pub fn cancelar_execucao(ficha: &str) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/execucoes/{}", codificar_url(ficha)), None).map(|_| ())
}

/// Uma linha do histórico de consultas da conexão.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ConsultaFeita {
    pub id: i64,
    pub sql: String,
    #[serde(default)]
    pub banco: String,
    /// "voce" ou "agente".
    #[serde(default)]
    pub origem: String,
    #[serde(default)]
    pub agente_id: i64,
    #[serde(default)]
    pub momento: String,
    #[serde(default)]
    pub duracao_ms: i64,
    #[serde(default)]
    pub linhas: i64,
    #[serde(default)]
    pub erro: bool,
    #[serde(default)]
    pub altera: bool,
    /// Pedido do agente: "aprovada", "recusada", "expirou" ou "cancelada".
    #[serde(default)]
    pub resultado: String,
    /// "14:32" hoje, "02/10" antes.
    #[serde(default)]
    pub hora: String,
}

#[derive(Deserialize)]
struct Historico {
    #[serde(default, deserialize_with = "lista_ou_nulo")]
    consultas: Vec<ConsultaFeita>,
}

pub fn historico(id: i64) -> Result<Vec<ConsultaFeita>, String> {
    chamar::<Historico>("GET", &format!("/v1/conexoes/{id}/historico"), None).map(|h| h.consultas)
}

pub fn limpar_historico(id: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/conexoes/{id}/historico"), None).map(|_| ())
}

/// Um pedido de consulta de um agente, esperando você.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Aprovacao {
    pub id: String,
    pub conexao_id: i64,
    pub conexao: String,
    #[serde(default)]
    pub tipo: String,
    pub agente_id: i64,
    pub tarefa_id: i64,
    /// "Claude Code (dev)".
    #[serde(default)]
    pub agente: String,
    #[serde(default)]
    pub tarefa: String,
    pub sql: String,
    #[serde(default)]
    pub banco: String,
    #[serde(default)]
    pub limite: i64,
    #[serde(default)]
    pub criada_hora: String,
    #[serde(default)]
    pub expira_hora: String,
    #[serde(default)]
    pub precisa_senha: bool,
}

/// Aprovar (com a senha, se faltar) ou recusar (com um motivo opcional).
pub fn responder_aprovacao(id: &str, aprovar: bool, motivo: &str, senha: &str, guardar: bool) -> Result<(), String> {
    let corpo = json!({ "aprovar": aprovar, "motivo": motivo, "senha": senha, "guardar": guardar });
    chamar::<serde_json::Value>("POST", &format!("/v1/aprovacoes/{}", codificar_url(id)), Some(corpo)).map(|_| ())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn recorte_vira_consulta() {
        assert_eq!(Recorte::Perfil.consulta(), "");
        assert_eq!(Recorte::Workspace(2).consulta(), "&workspace=2");
        assert_eq!(Recorte::Projeto(7).consulta(), "&projeto=7");
    }

    #[test]
    fn sem_tempo_os_campos_ficam_em_zero() {
        // O núcleo com a opção desligada não manda os tempos.
        let deck: Deck = serde_json::from_value(json!({"tipo": "daily", "titulo": "Daily", "capa": {"numeros": {"concluidas": 1}},
            "slides": [{"tarefa_id": 1, "titulo": "A", "numeros": {"sessoes": 2}, "secao": "estudos · loja-web", "secao_id": 3, "workspace": "estudos"}]}))
        .unwrap();
        assert!(!deck.tempo_agentes && deck.capa.numeros.tempo_s == 0);
        assert_eq!((deck.slides[0].numeros.tempo_s, deck.slides[0].numeros.sessoes, deck.slides[0].secao_id), (0, 2, 3));
        let perfil: Perfil = serde_json::from_value(json!({"id": 1, "nome": "P", "tema": "escuro"})).unwrap();
        assert!(!perfil.tempo_agentes && perfil.aviso_captura);
    }

    #[test]
    fn daily_com_blocos_nulos_ainda_e_lida() {
        // Um núcleo da 0.2.0 mandava "blocos":null num projeto sem nada hoje.
        let d: Daily = serde_json::from_str(r#"{"periodo":"Hoje","hoje":{"titulo":"Hoje","blocos":null},"texto":"x","vazio":true}"#).unwrap();
        assert!(d.vazio && !d.tempo_agentes);
    }

    #[test]
    fn deck_com_listas_nulas() {
        let d: Deck = serde_json::from_str(
            r#"{"tipo":"daily","titulo":"Daily","capa":{"numeros":{"por_ferramenta":null},"destaques":null,"partes":null,"novas":null},
                "slides":[{"tarefa_id":3,"titulo":"T","partes":null,"feito":[{"parte":"Hoje","itens":null}],"anexos":null}],"mais":0}"#,
        )
        .unwrap();
        assert!(d.capa.destaques.is_empty() && d.capa.partes.is_empty());
        assert_eq!(d.slides[0].tarefa_id, 3);
        assert!(d.slides[0].anexos.is_empty() && d.slides[0].feito[0].itens.is_empty());
        assert!(d.fora.is_empty());
        let d: Deck = serde_json::from_str(r#"{"tipo":"daily","titulo":"Daily","fora":[{"tarefa_id":4,"titulo":"Tela nova","projeto":"loja-web"}]}"#).unwrap();
        assert_eq!((d.fora[0].tarefa_id, d.fora[0].titulo.as_str()), (4, "Tela nova"));
    }

    #[test]
    fn nome_de_arquivo_vai_codificado_na_url() {
        assert_eq!(codificar_url("demo da tela.mp4"), "demo%20da%20tela.mp4");
        assert_eq!(codificar_url("ação&x=1"), "a%C3%A7%C3%A3o%26x%3D1");
        assert_eq!(tipo_do_arquivo(std::path::Path::new("/x/Foto.JPG")), Some(("image/jpeg", false)));
        assert_eq!(tipo_do_arquivo(std::path::Path::new("/x/demo.mov")), Some(("video/quicktime", true)));
        assert_eq!(tipo_do_arquivo(std::path::Path::new("/x/foto.heic")), None);
    }

    #[test]
    fn erros_de_conexao_e_inesperados() {
        assert!(erro_de_conexao("núcleo indisponível: No such file or directory (os error 2)"));
        assert!(!erro_de_conexao("O período pode ter no máximo 92 dias."));
        assert!(erro_inesperado(&inesperada("/v1/x?y=1", "invalid type")));
    }
}

#[cfg(test)]
mod testes_bancos {
    use super::*;

    #[test]
    fn resultado_com_null_e_afetadas() {
        let r: Resultado =
            serde_json::from_str(r#"{"colunas":[{"nome":"id","tipo":"int4","numero":true}],"linhas":[["1"],[null]],"mais":true,"ms":3,"verbo":"SELECT"}"#)
                .unwrap();
        assert_eq!(r.linhas[1][0], None);
        assert!(r.mais && r.colunas[0].numero && r.afetadas.is_none());
        let r: Resultado = serde_json::from_str(r#"{"colunas":[],"linhas":[],"mais":false,"ms":3,"afetadas":12,"verbo":"UPDATE","altera":true}"#).unwrap();
        assert_eq!(r.afetadas, Some(12));
    }

    #[test]
    fn senha_recusada_vem_marcada() {
        let f: FalhaBanco = serde_json::from_str(r#"{"erro":"Usuário ou senha recusados.","detalhe":"Error 1045","senha_recusada":true}"#).unwrap();
        assert!(f.senha_recusada);
        let f: FalhaBanco = serde_json::from_str(r#"{"erro":"Não conectou.","detalhe":"x"}"#).unwrap();
        assert!(!f.senha_recusada);
    }

    #[test]
    fn campos_vao_no_formato_do_nucleo() {
        let c = CamposConexao { nome: "loja-web-dev".into(), tipo: "postgres".into(), porta: 5432, ..Default::default() };
        let v = corpo_conexao(&c, Some("x"), true);
        assert_eq!(v["nome"], "loja-web-dev");
        assert_eq!(v["ssl_ca"], "");
        assert_eq!(v["senha"], "x");
        assert!(corpo_conexao(&c, None, false).get("senha").is_none());
    }
}

/// Uma rotina do workspace (veja o núcleo: dados.Rotina), com a próxima
/// rodada da agenda já em texto.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Rotina {
    pub id: i64,
    pub workspace_id: i64,
    pub nome: String,
    pub pedido: String,
    #[serde(default)]
    pub do_quadro: bool,
    #[serde(default)]
    pub do_codigo: bool,
    #[serde(default)]
    pub dias: i64,
    #[serde(default)]
    pub agenda_dias: Vec<u8>,
    #[serde(default)]
    pub agenda_hora: String,
    #[serde(default)]
    pub ativa: bool,
    #[serde(default)]
    pub ultima: Option<Rodada>,
    #[serde(default)]
    pub proxima_texto: String,
}

/// Uma vez que a rotina rodou. `texto` só vem em `rodada(id)`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Rodada {
    pub id: i64,
    pub rotina_id: i64,
    #[serde(default)]
    pub momento: String,
    #[serde(default)]
    pub momento_texto: String,
    #[serde(default)]
    pub origem: String,
    #[serde(default)]
    pub estado: String,
    #[serde(default)]
    pub de: String,
    #[serde(default)]
    pub ate: String,
    #[serde(default)]
    pub texto: String,
    #[serde(default)]
    pub resumo: String,
    #[serde(default)]
    pub erro: String,
}

/// O que a tela manda ao criar ou editar uma rotina.
#[derive(Clone, Debug, Default, Serialize)]
pub struct NovaRotina {
    pub nome: String,
    pub pedido: String,
    pub do_quadro: bool,
    pub do_codigo: bool,
    pub dias: i64,
    pub agenda_dias: Vec<u8>,
    pub agenda_hora: String,
    pub ativa: bool,
}

#[derive(Deserialize)]
struct ListaRotinas {
    rotinas: Vec<Rotina>,
    #[serde(default)]
    claude: bool,
}

/// As rotinas do workspace e se o Claude Code está instalado.
pub fn rotinas(workspace: i64) -> Result<(Vec<Rotina>, bool), String> {
    chamar::<ListaRotinas>("GET", &format!("/v1/workspaces/{workspace}/rotinas"), None).map(|l| (l.rotinas, l.claude))
}

pub fn criar_rotina(workspace: i64, nova: &NovaRotina) -> Result<Rotina, String> {
    chamar("POST", &format!("/v1/workspaces/{workspace}/rotinas"), Some(serde_json::to_value(nova).unwrap_or_default()))
}

pub fn editar_rotina(id: i64, nova: &NovaRotina) -> Result<Rotina, String> {
    chamar("PATCH", &format!("/v1/rotinas/{id}"), Some(serde_json::to_value(nova).unwrap_or_default()))
}

pub fn remover_rotina(id: i64) -> Result<(), String> {
    chamar::<serde_json::Value>("DELETE", &format!("/v1/rotinas/{id}"), None).map(|_| ())
}

/// Começa uma rodada; o resultado chega pelo evento rodada.terminou.
pub fn rodar_rotina(id: i64) -> Result<Rodada, String> {
    chamar("POST", &format!("/v1/rotinas/{id}/rodar"), None)
}

#[derive(Deserialize)]
struct ListaRodadas {
    rodadas: Vec<Rodada>,
}

pub fn rodadas(rotina: i64) -> Result<Vec<Rodada>, String> {
    chamar::<ListaRodadas>("GET", &format!("/v1/rotinas/{rotina}/rodadas?max=30"), None).map(|l| l.rodadas)
}

pub fn rodada(id: i64) -> Result<Rodada, String> {
    chamar("GET", &format!("/v1/rodadas/{id}"), None)
}

// ----------------------------------------------------------------- Levar a Colmeia

#[derive(Deserialize, Clone, Debug)]
pub struct TarefaParaLevar {
    pub id: i64,
    pub titulo: String,
    pub projeto: String,
    pub coluna: String,
    #[serde(default)]
    pub atualizada_em: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct WorkspaceParaLevar {
    pub id: i64,
    pub nome: String,
    pub projetos: usize,
    pub tarefas: Vec<TarefaParaLevar>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct PerfilParaLevar {
    pub id: i64,
    pub nome: String,
    pub workspaces: Vec<WorkspaceParaLevar>,
    pub bancos: usize,
    pub conhecimento: usize,
    pub rotinas: usize,
    pub comandos: usize,
    pub contas_ia: usize,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ConteudoParaLevar {
    pub perfis: Vec<PerfilParaLevar>,
    #[serde(default)]
    pub pasta: String,
    #[serde(default)]
    pub chaveiro: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ProjetoNoPacote {
    pub id: i64,
    pub nome: String,
    pub caminho: String,
    #[serde(default)]
    pub workspace: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Manifesto {
    #[serde(default)]
    pub versao: String,
    #[serde(default)]
    pub criado_em: String,
    #[serde(default)]
    pub perfis: Vec<String>,
    #[serde(default)]
    pub projetos: Vec<ProjetoNoPacote>,
    #[serde(default)]
    pub tarefas: usize,
    #[serde(default)]
    pub anexos: usize,
    #[serde(default)]
    pub paginas: usize,
    #[serde(default)]
    pub conversas: usize,
    #[serde(default)]
    pub senhas: usize,
    #[serde(default)]
    pub contas: usize,
    #[serde(default)]
    pub bytes: i64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct LeituraPacote {
    #[serde(default)]
    pub pede_senha: bool,
    pub manifesto: Option<Manifesto>,
    #[serde(default)]
    pub nova: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct PacoteTrazido {
    #[serde(default)]
    pub senhas: usize,
}

pub fn conteudo_para_levar() -> Result<ConteudoParaLevar, String> {
    chamar("GET", "/v1/pacote/conteudo", None)
}

/// Gera o arquivo: com muitas imagens, leva alguns minutos.
pub fn gerar_pacote(opcoes: serde_json::Value) -> Result<Manifesto, String> {
    chamar_ate("POST", "/v1/pacote/gerar", Some(opcoes), std::time::Duration::from_secs(900))
}

pub fn ler_pacote(caminho: &str, senha: &str) -> Result<LeituraPacote, String> {
    chamar_ate("POST", "/v1/pacote/ler", Some(json!({ "caminho": caminho, "senha": senha })), std::time::Duration::from_secs(120))
}

pub fn trazer_pacote(caminho: &str, senha: &str, pastas: &std::collections::HashMap<i64, String>) -> Result<PacoteTrazido, String> {
    let pastas: serde_json::Map<String, serde_json::Value> = pastas.iter().map(|(id, p)| (id.to_string(), json!(p))).collect();
    chamar_ate("POST", "/v1/pacote/trazer", Some(json!({ "caminho": caminho, "senha": senha, "pastas": pastas })), std::time::Duration::from_secs(900))
}
