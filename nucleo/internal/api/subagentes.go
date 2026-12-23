package api

import (
	"context"
	"errors"
	"net/http"
	"os"
	"strconv"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
)

// subagenteNaTela leva as horas em segundos Unix: a tela conta o tempo que
// passa sem pedir de novo.
type subagenteNaTela struct {
	ID          string            `json:"id"`
	Tipo        string            `json:"tipo"`
	Descricao   string            `json:"descricao"`
	Estado      string            `json:"estado"`
	Inicio      int64             `json:"inicio"`
	Ultima      int64             `json:"ultima"`
	Passo       *sessoes.Mensagem `json:"passo,omitempty"`
	Ferramentas int               `json:"ferramentas"`
}

// subagentesDe lista os subagentes que o Claude Code abriu na conversa do
// agente; outra ferramenta não os guarda, e a lista vem vazia.
func (s *Servidor) subagentesDe(ctx context.Context, agente int64) ([]subagenteNaTela, error) {
	lista := []subagenteNaTela{}
	_, caminho, err := s.arquivoDaConversa(ctx, agente)
	if err != nil || caminho == "" {
		return lista, err
	}
	var desde time.Time
	if sessao, ok := s.Agentes.Pegar(agente); ok && s.Agentes.Ativa(agente) {
		desde = sessao.Inicio()
	}
	for _, a := range s.subagentes.Listar(caminho, desde) {
		n := subagenteNaTela{ID: a.ID, Tipo: a.Tipo, Descricao: a.Descricao, Estado: a.Estado, Passo: a.Passo, Ferramentas: a.Ferramentas}
		if !a.Inicio.IsZero() {
			n.Inicio, n.Ultima = a.Inicio.Unix(), a.Ultima.Unix()
		}
		lista = append(lista, n)
	}
	return lista, nil
}

func (s *Servidor) mensagensDoSubagente(ctx context.Context, agente int64, sub string, maximo int) ([]sessoes.Mensagem, error) {
	_, caminho, err := s.arquivoDaConversa(ctx, agente)
	if err != nil {
		return nil, err
	}
	if caminho != "" {
		mensagens, err := sessoes.MensagensDoSubagente(caminho, sub, maximo)
		if err == nil {
			return mensagens, nil
		}
		if !errors.Is(err, os.ErrNotExist) {
			return nil, err
		}
	}
	return nil, dados.ErrInvalido{Motivo: "esse subagente não está na conversa do agente"}
}

func maximoDeMensagens(r *http.Request, padrao int) int {
	if n, err := strconv.Atoi(r.URL.Query().Get("max")); err == nil && n > 0 {
		return min(n, 2000)
	}
	return padrao
}

// subagentesDoAgente: GET /v1/agentes/{id}/subagentes.
func (s *Servidor) subagentesDoAgente(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	lista, err := s.subagentesDe(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"subagentes": lista})
}

// conversaDoSubagente: GET /v1/agentes/{id}/subagentes/{sub}?max=400.
func (s *Servidor) conversaDoSubagente(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	mensagens, err := s.mensagensDoSubagente(r.Context(), id, r.PathValue("sub"), maximoDeMensagens(r, 400))
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"mensagens": mensagens})
}

// agentePedido é o agente de quem se quer ver os subagentes: o do token ou,
// por ?agente=, outro do mesmo projeto.
func (s *Servidor) agentePedido(r *http.Request, q quemAgente) (int64, error) {
	pedido := r.URL.Query().Get("agente")
	if pedido == "" {
		return q.ctx.ID, nil
	}
	fora := dados.ErrInvalido{Motivo: "esse agente não é deste projeto"}
	id, err := strconv.ParseInt(pedido, 10, 64)
	if err != nil {
		return 0, fora
	}
	agente, err := s.Banco.Agente(r.Context(), id)
	if err != nil {
		return 0, fora
	}
	_, projeto, _, err := s.Banco.Tarefa(r.Context(), agente.TarefaID)
	if err != nil || projeto.ID != q.projeto.ID {
		return 0, fora
	}
	return id, nil
}

func (s *Servidor) agenteListarSubagentes(w http.ResponseWriter, r *http.Request, q quemAgente) {
	id, err := s.agentePedido(r, q)
	if err != nil {
		responderErro(w, err)
		return
	}
	lista, err := s.subagentesDe(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"subagentes": lista, "agora": time.Now().Unix()})
}

func (s *Servidor) agenteLerSubagente(w http.ResponseWriter, r *http.Request, q quemAgente) {
	id, err := s.agentePedido(r, q)
	if err != nil {
		responderErro(w, err)
		return
	}
	mensagens, err := s.mensagensDoSubagente(r.Context(), id, r.PathValue("sub"), maximoDeMensagens(r, 20))
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"mensagens": mensagens})
}
