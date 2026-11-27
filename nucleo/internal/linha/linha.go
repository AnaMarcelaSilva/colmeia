// Package linha transforma o histórico de eventos na linha do tempo e nos
// resumos de daily e sprint. Tudo aqui é cálculo sem efeito colateral: recebe
// os eventos, o "agora" e o fuso, e devolve textos em português prático,
// prontos para falar. Os textos ficam no núcleo para qualquer tela (a desktop,
// o celular no futuro) mostrar o mesmo.
package linha

import (
	"encoding/json"
	"fmt"
	"sort"
	"strings"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/ferramentas"
)

// Movimentos da mesma tarefa mais próximos que isso viram uma linha só.
const juntarMovimentos = 10 * time.Minute

// Contexto é o que os eventos sozinhos não dizem: o momento e o fuso, os nomes
// atuais (para eventos antigos, gravados sem título) e o que existe agora.
type Contexto struct {
	Agora time.Time
	Fuso  *time.Location
	// Projetos e tarefas que existem agora, pelo id.
	Projetos map[int64]string
	Tarefas  map[int64]TarefaAtual
	// Agentes rodando agora, com o estado de cada um: uma sessão sem fim só
	// aparece como aberta se ainda roda.
	Ativos          map[int64]Ativo
	AnexosRemovidos map[int64]bool
	// Pedidos: o texto de cada pedido ao agente (o evento só tem o tamanho).
	Pedidos map[int64]string
	// VariosProjetos: o escopo é o perfil e há mais de um projeto, então o
	// nome do projeto aparece junto da tarefa nos textos.
	VariosProjetos bool
	// NomesNoEscopo são os projetos olhados, para o cabeçalho dos resumos.
	NomesNoEscopo []string
	// Escopo é o cabeçalho pronto ("estudos · 3 projetos", "todos os
	// projetos · 5 projetos", "loja-web"); vazio usa NomesNoEscopo.
	Escopo string
	// Workspaces: o nome do workspace de cada projeto. Ordem: a posição do
	// projeto na barra lateral (workspace e nome), que as seções seguem.
	Workspaces map[int64]string
	Ordem      map[int64]int
	// VariosWorkspaces: o recorte tem projetos de mais de um workspace; o
	// nome da seção leva o workspace na frente ("estudos · loja-web"), para
	// dois projetos com o mesmo nome não se confundirem.
	VariosWorkspaces bool
	// MostrarTempo: os textos e os números dizem quanto os agentes
	// trabalharam e esperaram você. O valor zero esconde (o padrão do
	// perfil): sem ele, nenhuma resposta leva tempo de agente.
	MostrarTempo bool
	// ForaDaDaily: as tarefas tiradas da daily de hoje. Elas saem da daily
	// (deck e texto), mas não da sprint nem da linha do tempo.
	ForaDaDaily map[int64]bool
	// DesdeDaily: a hora da última daily apresentada. Depois dela, a daily
	// só traz a tarefa com atividade mais nova ou que ainda não concluiu.
	DesdeDaily time.Time
	// ForaDaSprint: as tarefas tiradas da sprint fixa olhada. Elas saem do
	// resumo, do texto e do deck dessa sprint; a daily e a linha do tempo
	// continuam com elas.
	ForaDaSprint map[int64]bool
	// TitulosSprint: os títulos que as tarefas ganharam na sprint olhada
	// (só no resumo e no deck da sprint); a daily usa o da tarefa.
	TitulosSprint map[int64]string
	// Assuntos da sprint olhada, na ordem, e o assunto de cada tarefa: na
	// sprint, as tarefas com assunto saem do projeto e vão para a seção dele.
	Assuntos  []dados.Assunto
	AssuntoDa map[int64]int64
}

// assuntoDa diz o assunto da tarefa na sprint e a posição dele (-1 sem).
func (c Contexto) assuntoDa(tarefa int64) (int, dados.Assunto) {
	if id, ok := c.AssuntoDa[tarefa]; ok {
		for i, a := range c.Assuntos {
			if a.ID == id {
				return i, a
			}
		}
	}
	return -1, dados.Assunto{}
}

// antesComAssunto ordena as seções: os assuntos primeiro, na ordem deles;
// depois os projetos, na ordem da barra lateral.
func (c Contexto) antesComAssunto(posA, posB int, a, b int64, nomeA, nomeB string) bool {
	if posA >= 0 || posB >= 0 {
		if posA < 0 || posB < 0 {
			return posA >= 0
		}
		return posA < posB
	}
	return c.antesNaOrdem(a, b, nomeA, nomeB)
}

// semConversas tira as conversas soltas do que a daily e a sprint olham: os
// eventos delas e elas das tarefas atuais. Uma conversa é a que é conversa
// agora ou, já removida, a que nasceu conversa e não virou tarefa (pelo
// histórico). A que virou tarefa entra inteira, desde a conversa.
func (c Contexto) semConversas(eventos []dados.Evento) ([]dados.Evento, Contexto) {
	conversas := map[int64]bool{}
	for _, e := range eventos {
		switch e.Tipo {
		case "tarefa.criada":
			var d struct {
				Tipo string `json:"tipo"`
			}
			if json.Unmarshal(e.Dados, &d) == nil && d.Tipo == dados.TipoConversa {
				conversas[e.Escopo.Tarefa] = true
			}
		case "tarefa.virou_tarefa":
			delete(conversas, e.Escopo.Tarefa)
		}
	}
	for id, t := range c.Tarefas {
		if t.Conversa {
			conversas[id] = true
		} else {
			delete(conversas, id)
		}
	}
	if len(conversas) == 0 {
		return eventos, c
	}
	restantes := make([]dados.Evento, 0, len(eventos))
	for _, e := range eventos {
		if !conversas[e.Escopo.Tarefa] {
			restantes = append(restantes, e)
		}
	}
	tarefas := make(map[int64]TarefaAtual, len(c.Tarefas))
	for id, t := range c.Tarefas {
		if !conversas[id] {
			tarefas[id] = t
		}
	}
	c.Tarefas = tarefas
	return restantes, c
}

// semForaDaDaily tira os itens das tarefas fora da daily de hoje.
func (c Contexto) semForaDaDaily(itens []Item) []Item { return semFora(itens, c.ForaDaDaily) }

// semForaDaSprint tira os itens das tarefas fora da sprint olhada.
func (c Contexto) semForaDaSprint(itens []Item) []Item { return semFora(itens, c.ForaDaSprint) }

func semFora(itens []Item, fora map[int64]bool) []Item {
	if len(fora) == 0 {
		return itens
	}
	restantes := make([]Item, 0, len(itens))
	for _, item := range itens {
		if !fora[item.TarefaID] {
			restantes = append(restantes, item)
		}
	}
	return restantes
}

// escopo é o cabeçalho dos resumos e do deck ("" quando não há).
func (c Contexto) escopo() string {
	if c.Escopo != "" {
		return c.Escopo
	}
	if len(c.NomesNoEscopo) > 0 {
		return lista(c.NomesNoEscopo)
	}
	return ""
}

// workspaceDaSecao é o workspace que vai na frente do nome da seção (só
// quando o recorte tem mais de um).
func (c Contexto) workspaceDaSecao(projeto int64) string {
	if !c.VariosWorkspaces {
		return ""
	}
	return c.Workspaces[projeto]
}

// rotuloSecao: "loja-web", ou "estudos · loja-web" com mais de um workspace.
func (c Contexto) rotuloSecao(projeto int64, nome string) string {
	if nome == "" {
		nome = "sem projeto"
	}
	if ws := c.workspaceDaSecao(projeto); ws != "" {
		return ws + " · " + nome
	}
	return nome
}

// antesNaOrdem ordena projetos como a barra lateral; os que não estão no
// contexto (removidos) vão para o fim, pelo nome.
func (c Contexto) antesNaOrdem(a, b int64, nomeA, nomeB string) bool {
	oa, okA := c.Ordem[a]
	ob, okB := c.Ordem[b]
	switch {
	case okA && okB && oa != ob:
		return oa < ob
	case okA != okB:
		return okA
	}
	return nomeA < nomeB
}

// Ativo é um agente rodando agora: o estado e desde quando (a última
// mudança, a mesma hora que o cartão mostra).
type Ativo struct {
	Estado string
	Desde  time.Time
	Tarefa int64
}

type TarefaAtual struct {
	ID        int64
	Titulo    string
	Coluna    string
	ProjetoID int64
	// Conversa: é uma conversa solta, fora do quadro. A linha do tempo
	// mostra o que acontece nela; a daily e a sprint, não (veja semConversas).
	Conversa bool
}

// Item é uma linha da linha do tempo.
type Item struct {
	Evento    int64   `json:"evento"`
	Momento   string  `json:"momento"`
	Hora      string  `json:"hora"`
	Tipo      string  `json:"tipo"`
	Texto     string  `json:"texto"`
	ProjetoID int64   `json:"projeto_id,omitempty"`
	Projeto   string  `json:"projeto,omitempty"`
	TarefaID  int64   `json:"tarefa_id,omitempty"`
	AgenteID  int64   `json:"agente_id,omitempty"`
	Removida  bool    `json:"removida,omitempty"`
	Anexos    []int64 `json:"anexos,omitempty"`
	// Videos são os anexos (de Anexos) que são vídeos: a tela não pede imagem deles.
	Videos []int64 `json:"videos,omitempty"`
	// ConexaoID: o item é de uma conexão de banco (o clique abre ela).
	ConexaoID int64 `json:"conexao_id,omitempty"`
	// Curto é o texto sem o nome da tarefa, para quando ela já aparece em
	// volta (o cartão da tarefa na linha do tempo, o slide da apresentação).
	Curto string `json:"curto,omitempty"`
	// Titulo e Coluna da tarefa agora (a coluna fica vazia se ela saiu).
	Titulo string `json:"titulo,omitempty"`
	Coluna string `json:"coluna,omitempty"`

	quando      time.Time
	titulo      string
	coluna      string // coluna final de um movimento
	peloAgente  bool   // o agente moveu a pedido da usuária
	ferramenta  string
	trabalhando int64
	// Sessão que terminou bem: o agente ("Claude Code (dev)") e o tempo que
	// esperou você, para a apresentação juntar as sessões numa linha.
	agente     string
	aguardando int64
	erro       bool
	descartado bool
	// Itens que o agente acrescentou à lousa (somados numa linha só), ou
	// apagou dela (acaoLousa "apagou").
	quantidade int
	acaoLousa  string
}

// Tipos de item (a tela escolhe o ponto pela tabela de estados).
const (
	TipoConcluiu     = "concluiu"
	TipoCriou        = "criou"
	TipoMoveu        = "moveu"
	TipoRemoveu      = "removeu"
	TipoSessao       = "sessao"
	TipoSessaoAberta = "sessao_aberta"
	// Sessão aberta de um agente que espera você agora.
	TipoSessaoAguardando = "sessao_aguardando"
	// Sessão aberta de um terminal parado: não é trabalho acontecendo.
	TipoSessaoParada = "sessao_parada"
	TipoErro         = "erro"
	TipoInterrompido = "interrompido"
	TipoCaptura      = "captura"
	TipoProjeto      = "projeto"
	TipoNota         = "nota"
	// Pedidos ao agente pela daily, pela sprint ou pela apresentação.
	TipoPedido           = "pedido"
	TipoPedidoEntregue   = "pedido_entregue"
	TipoPedidoRespondido = "pedido_respondido"
	TipoPedidoCancelado  = "pedido_cancelado"
	TipoPedidoFalhou     = "pedido_falhou"
	// Nota escrita pelo agente (pelas ferramentas da Colmeia).
	TipoNotaAgente = "nota_agente"
	// Navegador da tarefa.
	TipoNavegador        = "navegador"
	TipoNavegadorFechado = "navegador_fechado"
	// O agente acrescentou itens à lousa da tarefa.
	TipoLousa = "lousa"
	// Uma configuração do Play proposta por um agente, e aceita por você.
	TipoPlay = "play"
	// Bancos de dados: suas consultas (juntas por conexão e dia), suas
	// alterações e as conexões criadas ou removidas.
	TipoBanco          = "banco"
	TipoBancoAlteracao = "banco_alteracao"
	// Um pedido de consulta do agente: aprovado, recusado ou expirado.
	TipoBancoAgente = "banco_agente"
)

type Dia struct {
	Dia    string `json:"dia"` // AAAA-MM-DD, no fuso
	Titulo string `json:"titulo"`
	Resumo string `json:"resumo"`
	Itens  []Item `json:"itens"`
	// Números do dia, para o cabeçalho (o que veio nesta página).
	Concluidas int `json:"concluidas"`
	Erros      int `json:"erros"`
	// TempoS só vai com o tempo dos agentes ligado.
	TempoS int64 `json:"tempo_s,omitempty"`
}

var nomesColuna = map[string]string{
	"backlog": "Backlog", "trabalhando": "Agente trabalhando", "aguardando": "Aguardando você", "revisao": "Revisão", "concluido": "Concluído",
}

var diasSemana = [...]string{"domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado"}
var meses = [...]string{"janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"}

// conteudo junta os campos que os eventos usam (gravados por versões
// diferentes: "tarefa" é um número nos antigos e o objeto inteiro nos novos).
type conteudo struct {
	Tarefa       json.RawMessage `json:"tarefa"`
	ID           int64           `json:"id"`
	Titulo       string          `json:"titulo"`
	Nome         string          `json:"nome"`
	ProjetoID    int64           `json:"projeto_id"`
	ProjetoNome  string          `json:"projeto_nome"`
	DeNome       string          `json:"de_nome"`
	Coluna       string          `json:"coluna"`
	ColunaAntes  string          `json:"coluna_antes"`
	Origem       string          `json:"origem"`
	Mudanca      struct{ Titulo, Coluna *string }
	Agente       int64  `json:"agente"`
	Ferramenta   string `json:"ferramenta"`
	Papel        string `json:"papel"`
	Motivo       string `json:"motivo"`
	Codigo       int    `json:"codigo"`
	Erro         bool   `json:"erro"`
	TrabalhandoS int64  `json:"trabalhando_s"`
	AguardandoS  int64  `json:"aguardando_s"`
	Anexo        int64  `json:"anexo"`
	Tipo         string `json:"tipo"`
	Periodo      string `json:"periodo"`
	Tamanho      int    `json:"tamanho"`
	Pedido       int64  `json:"pedido"`
	Descricao    string `json:"descricao"`
	Navegador    bool   `json:"navegador"`
	Modo         string `json:"modo"`
	NaLousa      bool   `json:"na_lousa"`
	Quantidade   int    `json:"quantidade"`
	Lousa        int64  `json:"lousa"`
	Comando      int64  `json:"comando"`
	PropostaPor  string `json:"proposta_por"`
	// Bancos de dados.
	ConexaoID      int64  `json:"conexao_id"`
	Conexao        string `json:"conexao"`
	Acao           string `json:"acao"`
	Verbo          string `json:"verbo"`
	Linhas         int64  `json:"linhas"`
	LinhasAfetadas int64  `json:"linhas_afetadas"`
	Resultado      string `json:"resultado"`
}

type tarefaNoEvento struct {
	ID        int64  `json:"id"`
	Titulo    string `json:"titulo"`
	Coluna    string `json:"coluna"`
	ProjetoID int64  `json:"projeto_id"`
}

// montador acompanha os nomes enquanto os eventos passam, do mais antigo ao mais novo.
type montador struct {
	c        Contexto
	titulos  map[int64]string
	projetos map[int64]string
	itens    []Item
	movendo  map[int64]int  // tarefa → índice do último movimento
	captura  map[int64]int  // tarefa → índice da última captura
	videos   map[int64]int  // tarefa → índice do último vídeo
	notas    map[string]int // tarefa e tipo → índice da última nota
	lousas   map[int64]int  // agente → índice do último acréscimo à lousa
	bancos   map[string]int // conexão e dia → índice das suas consultas
	abertas  map[int64]int  // agente → índice da sessão sem fim
	// Todas as mudanças de coluna, inclusive as automáticas (que não viram
	// item): a sprint refaz por elas onde cada tarefa estava no fim do período.
	colunas []mudancaDeColuna
}

type mudancaDeColuna struct {
	quando  time.Time
	tarefa  int64
	projeto int64
	coluna  string // "" quando a tarefa saiu
}

func novoMontador(c Contexto) *montador {
	if c.Fuso == nil {
		c.Fuso = time.Local
	}
	m := &montador{c: c, titulos: map[int64]string{}, projetos: map[int64]string{}, movendo: map[int64]int{}, captura: map[int64]int{}, abertas: map[int64]int{},
		videos: map[int64]int{}, notas: map[string]int{}, lousas: map[int64]int{}, bancos: map[string]int{}}
	for id, nome := range c.Projetos {
		m.projetos[id] = nome
	}
	for id, t := range c.Tarefas {
		m.titulos[id] = t.Titulo
	}
	return m
}

// titulo: o da sprint olhada, se a tarefa ganhou um; senão, o da tarefa (o
// histórico atualiza m.titulos ao montar, por isso a sprint vem antes).
func (m *montador) titulo(id int64) string {
	if t := m.c.TitulosSprint[id]; t != "" {
		return t
	}
	if t := m.titulos[id]; t != "" {
		return t
	}
	return fmt.Sprintf("tarefa #%d", id)
}

func (m *montador) nomeProjeto(id int64) string { return m.projetos[id] }

// cita é o título entre aspas. O projeto não entra: na linha do tempo ele
// já aparece na etiqueta do item (nos resumos, veja nomeNoTexto).
func (m *montador) cita(tarefa, _ int64) string {
	return "“" + m.titulo(tarefa) + "”"
}

func agente(ferramenta, papel string) string {
	nome := ferramentas.Nome(ferramenta)
	if papel != "" {
		nome += " (" + papel + ")"
	}
	return nome
}

// Duracao em português curto: "1h05", "12 min", "menos de 1 min".
func Duracao(segundos int64) string {
	switch {
	case segundos < 60:
		return "menos de 1 min"
	case segundos < 3600:
		return fmt.Sprintf("%d min", segundos/60)
	default:
		return fmt.Sprintf("%dh%02d", segundos/3600, (segundos%3600)/60)
	}
}

func (m *montador) novo(e dados.Evento, quando time.Time, tipo string) *Item {
	m.itens = append(m.itens, Item{
		Evento: e.ID, Momento: e.Momento, Tipo: tipo, quando: quando,
		ProjetoID: e.Escopo.Projeto, Projeto: m.nomeProjeto(e.Escopo.Projeto), TarefaID: e.Escopo.Tarefa, AgenteID: e.Escopo.Agente,
	})
	return &m.itens[len(m.itens)-1]
}

// passar lê um evento e cria (ou junta) o item dele.
func (m *montador) passar(e dados.Evento) {
	quando, err := time.Parse(time.RFC3339Nano, e.Momento)
	if err != nil {
		return
	}
	var d conteudo
	json.Unmarshal(e.Dados, &d)
	var t tarefaNoEvento
	if len(d.Tarefa) > 0 && d.Tarefa[0] == '{' {
		json.Unmarshal(d.Tarefa, &t)
	}
	if d.ProjetoNome != "" && e.Escopo.Projeto != 0 {
		m.projetos[e.Escopo.Projeto] = d.ProjetoNome
	}
	tarefa, projeto := e.Escopo.Tarefa, e.Escopo.Projeto

	switch e.Tipo {
	case "projeto.criado":
		m.projetos[d.ID] = d.Nome
		item := m.novo(e, quando, TipoProjeto)
		item.Projeto = d.Nome
		item.Texto = "Adicionou o projeto " + d.Nome + "."
	case "projeto.removido":
		item := m.novo(e, quando, TipoProjeto)
		item.Texto = "Tirou o projeto " + cmpOr(d.ProjetoNome, m.nomeProjeto(projeto), "sem nome") + " da Colmeia."
	case "tarefa.criada":
		m.titulos[d.ID] = d.Titulo
		m.colunas = append(m.colunas, mudancaDeColuna{quando, d.ID, projeto, "backlog"})
		item := m.novo(e, quando, TipoCriou)
		item.titulo = d.Titulo
		item.Texto = "Criou a tarefa “" + d.Titulo + "”"
		item.Curto = "Tarefa criada."
		// No evento da criação, o tipo da tarefa ("conversa" ou "tarefa").
		if d.Tipo == dados.TipoConversa {
			item.Texto = "Começou a conversa “" + d.Titulo + "”"
			item.Curto = "Conversa começada."
		}
		if nome := m.nomeProjeto(projeto); nome != "" {
			item.Texto += " em " + nome
		}
		item.Texto += "."
	case "tarefa.atualizada":
		m.atualizada(e, quando, d, t)
	case "tarefa.virou_tarefa":
		// A mudança de título ou de coluna no mesmo pedido conta como de costume.
		m.atualizada(e, quando, d, t)
		item := m.novo(e, quando, TipoCriou)
		item.titulo = m.titulo(tarefa)
		item.Texto = "A conversa " + m.cita(tarefa, projeto) + " virou tarefa."
		item.Curto = "Conversa virou tarefa."
	case "tarefa.transferida":
		if t.ID != 0 {
			m.titulos[tarefa] = t.Titulo
			m.colunas = append(m.colunas, mudancaDeColuna{quando, tarefa, projeto, t.Coluna})
		}
		item := m.novo(e, quando, TipoMoveu)
		item.peloAgente = d.Origem == dados.OrigemAgente
		item.Texto = "Levou " + m.cita(tarefa, projeto) + " de " + cmpOr(d.DeNome, "outro projeto") + " para " + cmpOr(d.ProjetoNome, m.nomeProjeto(projeto), "outro projeto") + "."
		if item.peloAgente {
			item.Texto = "O agente levou " + m.cita(tarefa, projeto) + " de " + cmpOr(d.DeNome, "outro projeto") + " para " + cmpOr(d.ProjetoNome, m.nomeProjeto(projeto), "outro projeto") + ", a pedido."
		}
		item.Curto = "Veio de " + cmpOr(d.DeNome, "outro projeto") + "."
	case "tarefa.removida":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		item := m.novo(e, quando, TipoRemoveu)
		item.Texto = "Removeu a tarefa " + m.cita(tarefa, projeto) + "."
		item.Curto = "Tarefa removida."
		delete(m.movendo, tarefa)
		m.colunas = append(m.colunas, mudancaDeColuna{quando, tarefa, projeto, ""})
	case "agente.iniciou":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		ativo, roda := m.c.Ativos[e.Escopo.Agente]
		if !roda {
			return // terminou depois (o fim conta a sessão) ou o núcleo caiu sem gravar o fim
		}
		item := m.novo(e, quando, TipoSessaoAberta)
		item.ferramenta = d.Ferramenta
		agoraFaz := " trabalhando agora em "
		switch ativo.Estado {
		case "aguardando":
			item.Tipo, agoraFaz = TipoSessaoAguardando, " esperando você em "
		case "ocioso":
			item.Tipo, agoraFaz = TipoSessaoParada, " parado em "
		}
		// Sem o tempo dos agentes, nada de "desde": "esperando você desde
		// 14:26" diz quanto ele esperou.
		if !m.c.MostrarTempo {
			item.Texto = agente(d.Ferramenta, d.Papel) + agoraFaz + m.cita(tarefa, projeto) + "."
			item.Curto = agente(d.Ferramenta, d.Papel) + strings.TrimSuffix(agoraFaz, " em ") + "."
			m.abertas[e.Escopo.Agente] = len(m.itens) - 1
			return
		}
		// "desde" é a última mudança de estado, como no cartão; sem ela, o início.
		desde := ativo.Desde
		if desde.IsZero() {
			desde = quando
		}
		// A hora do item é a mesma do texto ("esperando você desde 14:26" às 14:26).
		if desde.After(item.quando) {
			item.quando = desde
		}
		item.Texto = agente(d.Ferramenta, d.Papel) + agoraFaz + m.cita(tarefa, projeto) + " desde " + desde.In(m.c.Fuso).Format("15:04") + "."
		item.Curto = agente(d.Ferramenta, d.Papel) + strings.TrimSuffix(agoraFaz, " em ") + " desde " + desde.In(m.c.Fuso).Format("15:04") + "."
		m.abertas[e.Escopo.Agente] = len(m.itens) - 1
	case "agente.terminou":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		if i, ok := m.abertas[e.Escopo.Agente]; ok {
			m.itens[i].descartado = true
			delete(m.abertas, e.Escopo.Agente)
		}
		m.terminou(e, quando, d)
	case "anexo.adicionado":
		// Imagens e vídeos de uma lousa aparecem nela, não aqui.
		if m.c.AnexosRemovidos[d.Anexo] || d.NaLousa {
			return
		}
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		// Capturas seguidas da mesma tarefa viram uma linha com várias
		// miniaturas; vídeos seguidos, outra.
		juntas := m.captura
		if d.Tipo == "video" {
			juntas = m.videos
		}
		if i, ok := juntas[tarefa]; ok && tarefa != 0 && quando.Sub(m.itens[i].quando) <= juntarMovimentos && !m.itens[i].descartado {
			item := &m.itens[i]
			item.Anexos = append(item.Anexos, d.Anexo)
			if d.Tipo == "video" {
				item.Videos = append(item.Videos, d.Anexo)
			}
			item.quando, item.Momento, item.Evento = quando, e.Momento, e.ID
			item.Texto = textoCaptura(len(item.Anexos), d, m.citaSeHouver(tarefa, projeto))
			item.Curto = textoCaptura(len(item.Anexos), d, "")
			return
		}
		item := m.novo(e, quando, TipoCaptura)
		item.Anexos = []int64{d.Anexo}
		if d.Tipo == "video" {
			item.Videos = []int64{d.Anexo}
		}
		item.Texto = textoCaptura(1, d, m.citaSeHouver(tarefa, projeto))
		if tarefa != 0 {
			item.Curto = textoCaptura(1, d, "")
			juntas[tarefa] = len(m.itens) - 1
		}
	case "nota.atualizada":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		onde, de := "na daily", "da daily"
		if d.Tipo == "sprint" {
			onde, de = "na sprint", "da sprint"
		}
		chave := fmt.Sprintf("%d/%s", tarefa, d.Tipo)
		texto, curto := "Anotou "+onde+" sobre "+m.cita(tarefa, projeto)+".", "Anotou "+onde+"."
		if d.Tamanho == 0 {
			texto, curto = "Apagou a nota "+de+" de "+m.cita(tarefa, projeto)+".", "Apagou a nota "+de+"."
		}
		tipo := TipoNota
		if d.Agente != 0 {
			chave += "/agente"
			tipo = TipoNotaAgente
			verbo := "complementou"
			if d.Modo == "substituir" {
				verbo = "reescreveu"
			}
			texto, curto = "O agente "+verbo+" a nota "+de+" de "+m.cita(tarefa, projeto)+".", "O agente "+verbo+" a nota "+de+"."
		}
		// Várias gravações seguidas (a nota salva ao perder o foco) viram uma linha.
		if i, ok := m.notas[chave]; ok && quando.Sub(m.itens[i].quando) <= juntarMovimentos && !m.itens[i].descartado {
			item := &m.itens[i]
			item.quando, item.Momento, item.Evento, item.Texto, item.Curto = quando, e.Momento, e.ID, texto, curto
			return
		}
		item := m.novo(e, quando, tipo)
		item.Texto, item.Curto = texto, curto
		m.notas[chave] = len(m.itens) - 1
	case "pedido.criado", "pedido.entregue", "pedido.respondido", "pedido.cancelado", "pedido.falhou":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		m.pedido(e, quando, d)
	case "lousa.agente":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		// Acréscimos (ou remoções) seguidos do mesmo agente viram uma linha,
		// com a soma.
		acao := d.Acao
		if acao == "" {
			acao = "acrescentou"
		}
		agenteDoEvento := e.Escopo.Agente
		if i, ok := m.lousas[agenteDoEvento]; ok && m.itens[i].acaoLousa == acao && quando.Sub(m.itens[i].quando) <= juntarMovimentos && !m.itens[i].descartado {
			item := &m.itens[i]
			item.quantidade += d.Quantidade
			item.quando, item.Momento, item.Evento = quando, e.Momento, e.ID
			item.Texto, item.Curto = textoLousa(agente(d.Ferramenta, d.Papel), acao, item.quantidade, m.cita(tarefa, projeto))
			return
		}
		item := m.novo(e, quando, TipoLousa)
		item.quantidade, item.acaoLousa = d.Quantidade, acao
		item.Texto, item.Curto = textoLousa(agente(d.Ferramenta, d.Papel), acao, d.Quantidade, m.cita(tarefa, projeto))
		m.lousas[agenteDoEvento] = len(m.itens) - 1
	case "banco.conexao", "banco.consulta", "banco.alteracao":
		m.banco(e, quando, d)
	case "comando.proposto", "comando.aceito":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		item := m.novo(e, quando, TipoPlay)
		play := "o Play “" + d.Nome + "”"
		if d.ProjetoNome != "" {
			play += " em " + d.ProjetoNome
		}
		if e.Tipo == "comando.proposto" {
			item.Curto = agente(d.Ferramenta, d.Papel) + " propôs " + play + "."
			item.Texto = agente(d.Ferramenta, d.Papel) + " propôs " + play + " (" + m.citaSeHouver(tarefa, projeto) + ")."
		} else {
			item.Curto = "Você aceitou " + play + ", proposto por " + d.PropostaPor + "."
			item.Texto = item.Curto
		}
		if tarefa == 0 {
			item.Texto = item.Curto
		}
	case "navegador.aberto", "navegador.captura", "navegador.fechado", "navegador.recusado":
		if d.Titulo != "" {
			m.titulos[tarefa] = d.Titulo
		}
		quem := "Você"
		if e.Escopo.Agente != 0 {
			quem = "O agente"
		}
		var texto, curto string
		tipo := TipoNavegador
		switch e.Tipo {
		case "navegador.aberto":
			curto = quem + " abriu o navegador"
			if d.Descricao != "" {
				curto += " em " + d.Descricao
			}
			texto = curto + " (" + m.cita(tarefa, projeto) + ")."
			curto += "."
		case "navegador.captura":
			texto, curto = quem+" capturou o navegador de "+m.cita(tarefa, projeto)+".", quem+" capturou o navegador."
		case "navegador.recusado":
			texto = "A captura do navegador de " + m.cita(tarefa, projeto) + " foi recusada: a página saiu da pasta da tarefa."
			curto = "A captura do navegador foi recusada: a página saiu da pasta da tarefa."
		default:
			tipo = TipoNavegadorFechado
			texto, curto = "O navegador de "+m.cita(tarefa, projeto)+" fechou.", "O navegador fechou."
		}
		item := m.novo(e, quando, tipo)
		item.Texto, item.Curto = texto, curto
	}
}

// pedido monta a linha de um pedido ao agente; o texto vem do contexto (o
// evento só tem o tamanho) e aparece cortado em uma linha.
func (m *montador) pedido(e dados.Evento, quando time.Time, d conteudo) {
	tarefa, projeto := e.Escopo.Tarefa, e.Escopo.Projeto
	citado := ""
	if texto := m.c.Pedidos[d.Pedido]; texto != "" {
		citado = " «" + encurtar(strings.ReplaceAll(texto, "\n", " "), 80) + "»"
	}
	var tipo, texto, curto string
	switch e.Tipo {
	case "pedido.criado":
		tipo = TipoPedido
		curto = "Pediu ao agente:" + citado
		if citado == "" {
			curto = "Pediu algo ao agente"
		}
		texto = curto + " em " + m.cita(tarefa, projeto) + "."
		curto += "."
	case "pedido.entregue":
		tipo, curto = TipoPedidoEntregue, "O agente recebeu o pedido"+citado+"."
		texto = "O agente de " + m.cita(tarefa, projeto) + " recebeu o pedido" + citado + "."
	case "pedido.respondido":
		tipo, curto = TipoPedidoRespondido, "O agente respondeu o pedido"+citado+"."
		texto = "O agente respondeu o pedido" + citado + " em " + m.cita(tarefa, projeto) + "."
	case "pedido.cancelado":
		tipo, curto = TipoPedidoCancelado, "Pedido cancelado"+citado+"."
		texto = "Cancelou o pedido" + citado + " em " + m.cita(tarefa, projeto) + "."
	default:
		tipo = TipoPedidoFalhou
		motivo := ""
		if d.Motivo != "" {
			motivo = ": " + d.Motivo
		}
		curto = "O pedido" + citado + " ficou sem resposta" + motivo + "."
		texto = "O pedido" + citado + " em " + m.cita(tarefa, projeto) + " ficou sem resposta" + motivo + "."
	}
	item := m.novo(e, quando, tipo)
	item.Texto, item.Curto = texto, curto
}

// banco monta as linhas dos bancos de dados (sem SQL nem resultado: o
// evento não tem). Suas consultas do mesmo dia na mesma conexão viram uma linha.
func (m *montador) banco(e dados.Evento, quando time.Time, d conteudo) {
	tarefa, projeto := e.Escopo.Tarefa, e.Escopo.Projeto
	if d.Titulo != "" && tarefa != 0 {
		m.titulos[tarefa] = d.Titulo
	}
	nome := cmpOr(d.Conexao, d.Nome, "sem nome")
	switch e.Tipo {
	case "banco.conexao":
		var texto string
		switch d.Acao {
		case "criada":
			texto = "Criou a conexão de banco " + nome + "."
		case "removida":
			texto = "Removeu a conexão de banco " + nome + "."
		default:
			return // editar a conexão é só ajuste
		}
		item := m.novo(e, quando, TipoBanco)
		item.Texto, item.Curto, item.ConexaoID = texto, texto, d.ConexaoID
	case "banco.alteracao":
		texto := fmt.Sprintf("Alterou o banco %s: %s, %s.", nome, d.Verbo, plural(int(d.LinhasAfetadas), "linha", "linhas"))
		if d.Erro {
			texto = fmt.Sprintf("Tentou alterar o banco %s (%s) e deu erro.", nome, d.Verbo)
		}
		item := m.novo(e, quando, TipoBancoAlteracao)
		item.Texto, item.Curto, item.ConexaoID = texto, texto, d.ConexaoID
	case "banco.consulta":
		if e.Escopo.Agente == 0 {
			chave := fmt.Sprintf("%d/%s", d.ConexaoID, diaDe(quando, m.c.Fuso))
			if i, ok := m.bancos[chave]; ok && !m.itens[i].descartado {
				item := &m.itens[i]
				item.quantidade++
				item.quando, item.Momento, item.Evento = quando, e.Momento, e.ID
				item.Texto = fmt.Sprintf("Consultou o banco %s (%d vezes).", nome, item.quantidade)
				item.Curto = item.Texto
				return
			}
			item := m.novo(e, quando, TipoBanco)
			item.quantidade, item.ConexaoID = 1, d.ConexaoID
			item.Texto = "Consultou o banco " + nome + "."
			item.Curto = item.Texto
			m.bancos[chave] = len(m.itens) - 1
			return
		}
		quem := agente(d.Ferramenta, d.Papel)
		var curto string
		switch d.Resultado {
		case "aprovada":
			curto = quem + " consultou o banco " + nome + " (aprovado por você)"
			if d.Erro {
				curto = quem + " consultou o banco " + nome + " (aprovado por você), mas deu erro"
			}
		case "recusada":
			curto = "Você recusou uma consulta do " + quem + " no banco " + nome
		case "expirou":
			curto = "Uma consulta do " + quem + " no banco " + nome + " expirou sem resposta"
		default:
			curto = "Uma consulta do " + quem + " no banco " + nome + " foi cancelada"
		}
		item := m.novo(e, quando, TipoBancoAgente)
		item.ConexaoID = d.ConexaoID
		item.Curto = curto + "."
		item.Texto = curto + " em " + m.cita(tarefa, projeto) + "."
	}
}

// textoLousa: "Claude Code (dev) acrescentou 6 itens à lousa de “X”."
func textoLousa(quem, acao string, n int, cita string) (string, string) {
	itens := plural(n, "item", "itens")
	if acao == "apagou" {
		return quem + " apagou " + itens + " da lousa de " + cita + ".", quem + " apagou " + itens + " da lousa."
	}
	return quem + " acrescentou " + itens + " à lousa de " + cita + ".", quem + " acrescentou " + itens + " à lousa."
}

func textoCaptura(n int, d conteudo, cita string) string {
	var texto string
	switch {
	case d.Tipo == "video" && n > 1:
		texto = fmt.Sprintf("%d vídeos anexados", n)
	case d.Tipo == "video":
		texto = "Vídeo anexado"
	case d.Origem == "captura" && d.Navegador:
		texto = "Captura do navegador"
	case d.Origem == "captura" && d.Ferramenta != "":
		texto = "Captura do terminal de " + agente(d.Ferramenta, d.Papel)
	case d.Origem == "captura":
		texto = "Captura do terminal"
	default:
		texto = "Imagem anexada"
	}
	if n > 1 && d.Tipo != "video" {
		texto = fmt.Sprintf("%s (%d imagens)", texto, n)
	}
	if cita != "" {
		texto += " em " + cita
	}
	return texto + "."
}

func (m *montador) citaSeHouver(tarefa, projeto int64) string {
	if tarefa == 0 {
		return ""
	}
	return m.cita(tarefa, projeto)
}

func (m *montador) atualizada(e dados.Evento, quando time.Time, d conteudo, t tarefaNoEvento) {
	tarefa, projeto := e.Escopo.Tarefa, e.Escopo.Projeto
	antes := m.titulo(tarefa)
	var colunaNova string
	if t.ID != 0 {
		m.titulos[tarefa] = t.Titulo
		if t.Coluna != d.ColunaAntes {
			colunaNova = t.Coluna
		}
	} else {
		if d.Mudanca.Titulo != nil {
			m.titulos[tarefa] = *d.Mudanca.Titulo
		}
		if d.Mudanca.Coluna != nil {
			colunaNova = *d.Mudanca.Coluna
		}
	}
	if colunaNova != "" {
		m.colunas = append(m.colunas, mudancaDeColuna{quando, tarefa, projeto, colunaNova})
	}
	// As mudanças automáticas entre Backlog, Trabalhando e Aguardando já
	// aparecem nas sessões dos agentes; aqui seriam só ruído. As que levam a
	// Revisão e a Concluído (a tarefa anda sozinha) são o caminho dela e
	// contam, como as suas: sem elas, a conclusão sumiria do histórico.
	if d.Origem == dados.OrigemAutomatica && colunaNova != "revisao" && colunaNova != "concluido" {
		return
	}
	if colunaNova == "" {
		if novo := m.titulo(tarefa); novo != antes && d.Mudanca.Titulo != nil {
			item := m.novo(e, quando, TipoMoveu)
			item.Texto = "Renomeou “" + antes + "” para “" + novo + "”."
			item.Curto = "Renomeada de “" + antes + "”."
		}
		return
	}
	if i, ok := m.movendo[tarefa]; ok && quando.Sub(m.itens[i].quando) <= juntarMovimentos && !m.itens[i].descartado {
		item := &m.itens[i]
		item.quando, item.Momento, item.Evento, item.coluna = quando, e.Momento, e.ID, colunaNova
		item.peloAgente = d.Origem == dados.OrigemAgente
		m.textoMovimento(item, tarefa, projeto)
		return
	}
	item := m.novo(e, quando, TipoMoveu)
	item.coluna = colunaNova
	item.peloAgente = d.Origem == dados.OrigemAgente
	m.textoMovimento(item, tarefa, projeto)
	m.movendo[tarefa] = len(m.itens) - 1
}

func (m *montador) textoMovimento(item *Item, tarefa, projeto int64) {
	item.titulo = m.titulo(tarefa)
	if item.peloAgente {
		onde := cmpOr(nomesColuna[item.coluna], item.coluna)
		item.Tipo = TipoMoveu
		if item.coluna == "concluido" {
			item.Tipo = TipoConcluiu
		}
		item.Texto = m.cita(tarefa, projeto) + " foi para " + onde + ", movida pelo agente a pedido."
		item.Curto = "Foi para " + onde + ", movida pelo agente a pedido."
		return
	}
	if item.coluna == "concluido" {
		item.Tipo = TipoConcluiu
		item.Texto = "Concluiu " + m.cita(tarefa, projeto) + "."
		item.Curto = "Concluída."
		return
	}
	item.Tipo = TipoMoveu
	item.Texto = m.cita(tarefa, projeto) + " foi para " + cmpOr(nomesColuna[item.coluna], item.coluna) + "."
	item.Curto = "Foi para " + cmpOr(nomesColuna[item.coluna], item.coluna) + "."
}

func (m *montador) terminou(e dados.Evento, quando time.Time, d conteudo) {
	tarefa, projeto := e.Escopo.Tarefa, e.Escopo.Projeto
	nome := agente(d.Ferramenta, d.Papel)
	item := m.novo(e, quando, TipoSessao)
	item.ferramenta, item.trabalhando, item.titulo = d.Ferramenta, d.TrabalhandoS, m.titulo(tarefa)
	if !m.c.MostrarTempo {
		item.trabalhando = 0
	}
	cita := m.cita(tarefa, projeto)
	switch d.Motivo {
	case "erro":
		item.Tipo, item.erro = TipoErro, true
		item.Texto = fmt.Sprintf("%s parou com erro (código %d) em %s.", nome, d.Codigo, cita)
		item.Curto = fmt.Sprintf("%s parou com erro (código %d).", nome, d.Codigo)
	case "interrompido":
		item.Tipo = TipoInterrompido
		item.Texto = nome + " foi interrompido em " + cita + "."
		item.Curto = nome + " foi interrompido."
	default:
		item.agente, item.aguardando = nome, d.AguardandoS
		if !m.c.MostrarTempo {
			// Sem o tempo dos agentes: a sessão conta, a duração não aparece
			// (e as somas por dia, projeto e ferramenta ficam em zero).
			item.trabalhando, item.aguardando = 0, 0
			item.Texto = nome + " terminou uma sessão em " + cita + "."
			item.Curto = nome + " terminou uma sessão."
			return
		}
		item.Texto = nome + " trabalhou " + Duracao(d.TrabalhandoS) + " em " + cita
		item.Curto = nome + " trabalhou " + Duracao(d.TrabalhandoS)
		if d.AguardandoS >= 60 {
			item.Texto += " e esperou você " + Duracao(d.AguardandoS)
			item.Curto += " e esperou você " + Duracao(d.AguardandoS)
		}
		item.Texto += "."
		item.Curto += "."
	}
}

func cmpOr(v ...string) string {
	for _, s := range v {
		if s != "" {
			return s
		}
	}
	return ""
}

// itens passa os eventos (em qualquer ordem) e devolve os itens do mais antigo
// ao mais novo, já com hora, projeto e "removida" preenchidos.
func (m *montador) montar(eventos []dados.Evento) []Item {
	ordenados := append([]dados.Evento(nil), eventos...)
	sort.Slice(ordenados, func(i, j int) bool { return ordenados[i].ID < ordenados[j].ID })
	for _, e := range ordenados {
		m.passar(e)
	}
	lista := make([]Item, 0, len(m.itens))
	for _, item := range m.itens {
		if item.descartado {
			continue
		}
		item.Hora = item.quando.In(m.c.Fuso).Format("15:04")
		if item.Projeto == "" {
			item.Projeto = m.nomeProjeto(item.ProjetoID)
		}
		if item.TarefaID != 0 {
			atual, existe := m.c.Tarefas[item.TarefaID]
			item.Removida = !existe
			item.Titulo, item.Coluna = m.titulo(item.TarefaID), atual.Coluna
		}
		lista = append(lista, item)
	}
	// Itens juntados (consultas do dia, movimentos, lousa) ficam com a hora
	// do último evento: a ordem segue essa hora.
	sort.SliceStable(lista, func(i, j int) bool { return lista[i].quando.Before(lista[j].quando) })
	return lista
}

func diaDe(t time.Time, fuso *time.Location) string { return t.In(fuso).Format("2006-01-02") }

// TituloDoDia: "Hoje · quinta, 1 de outubro", "Ontem", "sexta, 25 de setembro".
func TituloDoDia(dia string, agora time.Time, fuso *time.Location) string {
	d, err := time.ParseInLocation("2006-01-02", dia, fuso)
	if err != nil {
		return dia
	}
	hoje := agora.In(fuso)
	longo := fmt.Sprintf("%s, %d de %s", diasSemana[d.Weekday()], d.Day(), meses[d.Month()-1])
	if d.Year() != hoje.Year() {
		longo += fmt.Sprintf(" de %d", d.Year())
	}
	switch dia {
	case hoje.Format("2006-01-02"):
		return "Hoje · " + longo
	case hoje.AddDate(0, 0, -1).Format("2006-01-02"):
		return "Ontem · " + longo
	}
	return longo
}

func plural(n int, um, varios string) string {
	if n == 1 {
		return "1 " + um
	}
	return fmt.Sprintf("%d %s", n, varios)
}

// Montar agrupa os eventos em dias, do mais novo para o mais antigo, com os
// itens de cada dia também do mais novo para o mais antigo.
func Montar(eventos []dados.Evento, c Contexto) []Dia {
	m := novoMontador(c)
	itens := m.montar(eventos)
	// Na linha do tempo do recorte com mais de um workspace, a etiqueta do
	// projeto leva o workspace ("trabalho-x · loja-web").
	for i := range itens {
		if ws := c.workspaceDaSecao(itens[i].ProjetoID); ws != "" && itens[i].Projeto != "" {
			itens[i].Projeto = ws + " · " + itens[i].Projeto
		}
	}
	dias := []Dia{}
	for i := len(itens) - 1; i >= 0; i-- {
		item := itens[i]
		dia := diaDe(item.quando, m.c.Fuso)
		if len(dias) == 0 || dias[len(dias)-1].Dia != dia {
			dias = append(dias, Dia{Dia: dia, Titulo: TituloDoDia(dia, c.Agora, m.c.Fuso)})
		}
		dias[len(dias)-1].Itens = append(dias[len(dias)-1].Itens, item)
	}
	for i := range dias {
		var concluidas, erros int
		var segundos int64
		for _, item := range dias[i].Itens {
			switch item.Tipo {
			case TipoConcluiu:
				concluidas++
			case TipoErro:
				erros++
			}
			segundos += item.trabalhando
		}
		dias[i].Concluidas, dias[i].Erros, dias[i].TempoS = concluidas, erros, segundos
		partes := []string{}
		if concluidas > 0 {
			partes = append(partes, plural(concluidas, "concluída", "concluídas"))
		}
		if segundos >= 60 {
			partes = append(partes, "agentes "+Duracao(segundos))
		}
		dias[i].Resumo = strings.Join(partes, " · ")
	}
	return dias
}
