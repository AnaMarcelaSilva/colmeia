// Package api é o protocolo entre o núcleo e as telas, versionado desde o
// primeiro dia (/v1). O desktop fala com o núcleo exatamente como um cliente
// futuro (o celular) falaria: nenhuma regra de negócio fica na tela.
package api

import (
	"context"
	"encoding/json"
	"net/http"
	"path/filepath"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"github.com/coder/websocket"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/atualizacao"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/avisos"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/bancos"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/canal"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/chaveiro"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/demo"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/diagrama"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/terminal"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/voz"
)

// VersaoProtocolo muda só quando uma mudança quebra clientes antigos.
const VersaoProtocolo = 1

// Maior mensagem aceita de uma tela (digitação, tamanho, confirmação).
const limiteMensagem = 1 << 20

type Servidor struct {
	// Sessoes são os terminais de teste do modo demonstração; Agentes, os
	// terminais dos agentes de verdade, que aparecem e somem.
	Sessoes []*terminal.Sessao
	Agentes *terminal.Gerente
	// Execucoes são os terminais do "Play" (as configurações de execução dos
	// projetos), pelo id da configuração.
	Execucoes *terminal.Gerente
	Bytes     *atomic.Int64
	Versao    string
	// Demo liga as cargas de teste, que escrevem comandos nos terminais.
	Demo bool
	// Banco guarda perfis, projetos e tarefas; DirDados é onde ele e as contas
	// separadas das ferramentas ficam.
	Banco    *dados.Banco
	DirDados string
	// Avisos leva as mudanças às telas conectadas, na hora.
	Avisos *avisos.Barramento
	// Tempos do acompanhamento dos agentes (os testes encurtam).
	Tempos terminal.Tempos
	// AvisoHistorico explica à tela que o histórico foi alterado por fora.
	AvisoHistorico string
	// AoEncerrar desliga o núcleo (POST /v1/encerrar).
	AoEncerrar func()
	// tamanhoTela é o último tamanho (colunas<<16|linhas) que uma tela
	// informou pelo WebSocket de um terminal: um agente aberto sem tamanho
	// (pela abelha fixa, por exemplo) nasce nele, e não em 80x24 ou num
	// tamanho próprio, que embaralharia o terminal na Colmeia.
	tamanhoTela atomic.Uint32
	// Fichas são os tokens dos agentes (só em memória). DirCanal é a pasta
	// do canal (socket e token), onde ficam também o token e a configuração
	// MCP de cada agente; vazia, os agentes não ganham o MCP. Executavel é o
	// próprio colmeia-nucleo, que o Claude Code roda como servidor MCP.
	Fichas     *canal.Fichas
	DirCanal   string
	Executavel string
	// Navegadores: um Chrome controlado por perfil, aberto sob pedido.
	Navegadores *navegador.Gerente
	// Diagramas desenha os diagramas da leitura (sobe no primeiro pedido).
	Diagramas *diagrama.Desenho
	muDesenho sync.Mutex
	// paginasDesenhadas: as últimas imagens das páginas publicadas.
	paginasDesenhadas cacheDePaginas
	// planos acha o plano na conversa de cada agente (rota /plano).
	planos sessoes.Planos
	// subagentes segue os subagentes de cada conversa (rota /subagentes).
	subagentes sessoes.Subagentes
	// muPlano: uma escrita do plano por vez (veja agenteAtualizarPlano).
	muPlano sync.Mutex
	// Bancos de dados das conexões do perfil (pools e execuções), o chaveiro
	// onde ficam as senhas e o prazo para você aprovar um pedido do agente.
	Bancos         *bancos.Gerente
	Chaveiro       chaveiro.Chaveiro
	PrazoAprovacao time.Duration
	cofre          *cofre
	muAprovacoes   sync.Mutex
	aprovacoes     map[string]*aprovacao

	mu sync.Mutex // um agente abre por vez

	// Trabalhador das mudanças dos agentes (veja eventos.go).
	mudancas    chan mudancaAgente
	parado      chan struct{}
	trabalhou   chan struct{}
	muContextos sync.Mutex
	contextos   map[int64]dados.ContextoAgente

	// Entrega dos pedidos aos agentes (veja pedidos.go).
	muEntrega sync.Mutex
	adiadas   map[int64]*time.Timer
	// respondendo: pedidos entregues que o agente já começou a responder pela
	// nota. Se ele terminar a vez sem concluir_pedido, o pedido fecha sozinho.
	respondendo map[int64]bool

	// O uso que a statusLine dos agentes manda (veja uso.go).
	uso memoriaUso
	// A frase da reunião pedida aos agentes (veja frase.go).
	frases frases
	// A montagem da reunião de cada tarefa e as lousas da daily e da sprint (veja montagens.go).
	montagens montagens
	// As propostas de "Gerar sprint com IA" esperando aceitar (veja proposta.go).
	propostas propostas
	// As rotinas rodando agora e o agendador delas (veja rotinas.go).
	rotinas rotinasEmCurso

	// Os modelos de voz (veja voz.go): o Whisper do ditado e dos comandos
	// falados e a voz da abelha (Kokoro); vazios, ficam em DirDados/voz.
	// VozSmall é o Whisper small, opcional, no lugar do base para quem preferir.
	Voz      *voz.Gerente
	VozSmall *voz.Gerente
	Fala     *voz.Gerente
	whisper  *pacoteVoz
	small    *pacoteVoz
	kokoro   *pacoteVoz
	// A pergunta de cada perfil esperando o "sim" (veja comandovoz.go).
	confirmacoes confirmacoes
	listas       listas
	// A pergunta livre com IA de cada perfil em andamento (veja pergunta.go).
	perguntando perguntando

	// A versão nova (veja atualizacao.go); vazio, procura nas releases.
	Atualizacao       *atualizacao.Gerente
	atualizarAoFechar atomic.Bool
}

func (s *Servidor) Rotas() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /v1/versao", s.versao)
	mux.HandleFunc("GET /v1/estatisticas", s.estatisticas)
	mux.HandleFunc("GET /v1/terminais/{id}", s.terminal)
	if s.Agentes == nil {
		s.Agentes = terminal.NovoGerente()
	}
	if s.Execucoes == nil {
		s.Execucoes = terminal.NovoGerente()
	}
	if s.Avisos == nil {
		s.Avisos = avisos.Novo()
	}
	if s.Tempos == (terminal.Tempos{}) {
		s.Tempos = terminal.TemposPadrao
	}
	if s.Fichas == nil {
		s.Fichas = canal.NovasFichas()
	}
	s.adiadas = map[int64]*time.Timer{}
	s.respondendo = map[int64]bool{}
	s.uso.iniciar()
	s.frases.iniciar()
	s.montagens.iniciar()
	mux.HandleFunc("POST /v1/encerrar", s.encerrar)
	if s.Banco != nil {
		if s.Navegadores == nil {
			s.Navegadores = navegador.NovoGerente(filepath.Join(s.DirDados, "navegador"))
		}
		s.Navegadores.AoMudar = s.aoMudarNavegador
		s.iniciarBancos()
		s.Banco.AoGravar(s.publicarEventos)
		s.iniciarTrabalhador()
		s.rotasDados(mux)
		s.rotasTransferir(mux)
		s.rotasMontagens(mux)
		s.rotasPauta(mux)
		s.rotasRotinas(mux)
		s.iniciarRotinas()
		s.iniciarVoz(mux)
		s.iniciarAtualizacao(mux)
		s.rotasPacote(mux)
	}
	if s.Demo {
		mux.HandleFunc("POST /v1/demo/carga", s.carga)
	}
	return mux
}

func responderJSON(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(v)
}

func (s *Servidor) versao(w http.ResponseWriter, _ *http.Request) {
	responderJSON(w, map[string]any{"protocolo": VersaoProtocolo, "nucleo": s.Versao, "demo": s.Demo, "terminais": len(s.Sessoes)})
}

func (s *Servidor) estatisticas(w http.ResponseWriter, _ *http.Request) {
	responderJSON(w, map[string]any{"terminais": len(s.Sessoes), "agentes": s.Agentes.Quantidade(), "bytes": s.Bytes.Load()})
}

// encerrar desliga o núcleo pelo canal, sem precisar de kill: responde antes
// e desliga em seguida, encerrando os agentes como num SIGTERM.
func (s *Servidor) encerrar(w http.ResponseWriter, _ *http.Request) {
	if s.AoEncerrar == nil {
		http.Error(w, "este núcleo não pode ser encerrado pela API", http.StatusNotImplemented)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(http.StatusAccepted)
	json.NewEncoder(w).Encode(map[string]any{"ok": true})
	go s.AoEncerrar()
}

func (s *Servidor) carga(w http.ResponseWriter, r *http.Request) {
	if err := demo.Aplicar(s.Sessoes, r.URL.Query().Get("modo")); err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	responderJSON(w, map[string]any{"ok": true})
}

// Mensagem de texto da tela para o núcleo: tamanho, confirmação ou novo ritmo.
type mensagem struct {
	Cols, Rows uint16
	Ack        int64
	Intervalo  int64 // milissegundos
}

func (s *Servidor) terminal(w http.ResponseWriter, r *http.Request) {
	id, err := strconv.Atoi(r.PathValue("id"))
	if err != nil || id < 0 || id >= len(s.Sessoes) {
		http.Error(w, "terminal inexistente", http.StatusNotFound)
		return
	}
	s.transmitir(w, r, s.Sessoes[id])
}

// transmitir liga a tela a um terminal pelo WebSocket. Quando o programa do
// terminal termina, a tela recebe {"fim":true} e a conexão continua aberta
// para ela ver o que ficou escrito.
func (s *Servidor) transmitir(w http.ResponseWriter, r *http.Request, sessao *terminal.Sessao) {
	intervalo := terminal.IntervaloPadrao
	if ms, err := strconv.ParseInt(r.URL.Query().Get("intervalo"), 10, 64); err == nil {
		intervalo = time.Duration(ms) * time.Millisecond
	}
	// Sem InsecureSkipVerify: uma conexão com Origin de outro site é recusada.
	conn, err := websocket.Accept(w, r, nil)
	if err != nil {
		return
	}
	defer conn.CloseNow()
	conn.SetReadLimit(limiteMensagem)

	// A tela informa o tamanho já na conexão, para o programa redesenhar
	// nele antes de o histórico ser enviado.
	colunas, _ := strconv.ParseUint(r.URL.Query().Get("cols"), 10, 16)
	linhas, _ := strconv.ParseUint(r.URL.Query().Get("rows"), 10, 16)
	s.redimensionarPelaTela(sessao, uint16(colunas), uint16(linhas))
	cliente, historico := sessao.Conectar(intervalo)
	defer sessao.Desconectar(cliente)

	ctx, cancelar := context.WithCancel(r.Context())
	defer cancelar()
	go s.receber(ctx, cancelar, conn, sessao, cliente)

	if len(historico) > 0 && conn.Write(ctx, websocket.MessageBinary, historico) != nil {
		return
	}
	// Parado, não acorda: espera chegar saída, aguarda o intervalo do cliente
	// para juntar mais e envia tudo de uma vez.
	espera := time.NewTimer(0)
	<-espera.C
	fim := sessao.Fim()
	for {
		select {
		case <-ctx.Done():
			return
		case <-cliente.Aviso:
		case <-fim:
			fim = nil
			if bloco := sessao.Retirar(cliente); len(bloco) > 0 && conn.Write(ctx, websocket.MessageBinary, bloco) != nil {
				return
			}
			if conn.Write(ctx, websocket.MessageText, []byte(`{"fim":true}`)) != nil {
				return
			}
			continue
		}
		espera.Reset(cliente.Intervalo())
		select {
		case <-ctx.Done():
			return
		case <-espera.C:
		}
		if bloco := sessao.Retirar(cliente); len(bloco) > 0 {
			if conn.Write(ctx, websocket.MessageBinary, bloco) != nil {
				return
			}
		}
	}
}

// redimensionarPelaTela aplica o tamanho que a tela informou e o guarda
// para os próximos terminais abertos sem tamanho.
func (s *Servidor) redimensionarPelaTela(sessao *terminal.Sessao, colunas, linhas uint16) {
	t := terminal.Tamanho{Colunas: colunas, Linhas: linhas}
	if !t.Valido() {
		return
	}
	s.tamanhoTela.Store(uint32(colunas)<<16 | uint32(linhas))
	sessao.Redimensionar(colunas, linhas)
}

// tamanhoDaTela é o último tamanho informado por uma tela, ou o padrão.
func (s *Servidor) tamanhoDaTela() terminal.Tamanho {
	v := s.tamanhoTela.Load()
	return terminal.Tamanho{Colunas: uint16(v >> 16), Linhas: uint16(v & 0xffff)}.OuPadrao()
}

// receber trata o que vem da tela: binário é digitação; texto é controle.
func (s *Servidor) receber(ctx context.Context, cancelar func(), conn *websocket.Conn, sessao *terminal.Sessao, cliente *terminal.Cliente) {
	defer cancelar()
	for {
		tipo, dados, err := conn.Read(ctx)
		if err != nil {
			return
		}
		if tipo == websocket.MessageBinary {
			sessao.Escrever(dados)
			continue
		}
		var m mensagem
		if json.Unmarshal(dados, &m) != nil {
			continue
		}
		sessao.Confirmar(cliente, m.Ack)
		if m.Cols > 0 && m.Rows > 0 {
			s.redimensionarPelaTela(sessao, m.Cols, m.Rows)
		}
		if m.Intervalo > 0 {
			cliente.DefinirIntervalo(time.Duration(m.Intervalo) * time.Millisecond)
		}
	}
}
