package api

import (
	"context"
	"fmt"
	"net/http"
	"strings"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/arquivos"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/claudecode"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
)

// planoAtual é o plano mais novo do agente: o que ele mostrou com a
// ferramenta da Colmeia ou o que o Claude Code escreveu na conversa. Sem
// plano, o texto vem vazio.
func (s *Servidor) planoAtual(ctx context.Context, agente int64) (sessoes.Plano, error) {
	configuracao, caminho, err := s.arquivoDaConversa(ctx, agente)
	if err != nil {
		return sessoes.Plano{}, err
	}
	var plano sessoes.Plano
	if caminho != "" {
		plano, _ = s.planos.Ler(configuracao, caminho)
	}
	texto, quando, err := s.Banco.Plano(ctx, agente)
	if err != nil {
		return sessoes.Plano{}, err
	}
	if texto != "" && !quando.Before(plano.Alterado) {
		plano = sessoes.Plano{Texto: texto, Alterado: quando, Vez: plano.Vez}
	}
	return plano, nil
}

func (s *Servidor) agenteLerPlano(w http.ResponseWriter, r *http.Request, q quemAgente) {
	plano, err := s.planoAtual(r.Context(), q.ctx.ID)
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"texto": plano.Texto, "cortado": plano.Cortado})
}

// agenteMostrarPlano troca o plano pelo texto (ou pelo .md da pasta da
// tarefa) e abre a visualização dele na tela.
func (s *Servidor) agenteMostrarPlano(w http.ResponseWriter, r *http.Request, q quemAgente) {
	var pedido struct {
		Texto   string `json:"texto"`
		Caminho string `json:"caminho"`
	}
	// No JSON, cada quebra de linha ou aspa do texto ocupa mais de um byte.
	if err := lerAte(r, &pedido, 2*sessoes.MaxPlano+(64<<10)); err != nil {
		responderErro(w, err)
		return
	}
	texto := pedido.Texto
	switch {
	case pedido.Texto != "" && pedido.Caminho != "":
		responderErro(w, dados.ErrInvalido{Motivo: "mande o texto ou o caminho, não os dois"})
		return
	case pedido.Caminho != "":
		bruto, err := arquivos.LerInteiro(q.pasta, pedido.Caminho, sessoes.MaxPlano)
		if err != nil {
			responderErro(w, erroDeArquivo(err))
			return
		}
		texto = string(bruto)
	}
	s.muPlano.Lock()
	defer s.muPlano.Unlock()
	s.gravarPlano(w, r, q, texto, true)
}

// agenteAtualizarPlano troca um trecho do plano que está na tela.
func (s *Servidor) agenteAtualizarPlano(w http.ResponseWriter, r *http.Request, q quemAgente) {
	var pedido struct {
		De   string `json:"de"`
		Para string `json:"para"`
	}
	if err := lerAte(r, &pedido, 4*sessoes.MaxPlano); err != nil {
		responderErro(w, err)
		return
	}
	// O agente pode mandar várias trocas ao mesmo tempo: uma de cada vez,
	// para nenhuma apagar a outra.
	s.muPlano.Lock()
	defer s.muPlano.Unlock()
	plano, err := s.planoAtual(r.Context(), q.ctx.ID)
	if err != nil {
		responderErro(w, err)
		return
	}
	de := strings.ReplaceAll(pedido.De, "\r\n", "\n")
	texto := strings.ReplaceAll(plano.Texto, "\r\n", "\n")
	motivo := ""
	switch vezes := strings.Count(texto, de); {
	case texto == "":
		motivo = "ainda não há plano: use mostrar_plano"
	case plano.Cortado:
		motivo = "o plano é grande demais para trocar um trecho: mande um menor com mostrar_plano"
	case de == "":
		motivo = "diga em de o trecho a trocar"
	case vezes == 0:
		motivo = "o trecho não está no plano: confira com ler_plano"
	case vezes > 1:
		motivo = fmt.Sprintf("o trecho aparece %d vezes no plano: mande um trecho maior, que só apareça uma vez", vezes)
	}
	if motivo != "" {
		responderErro(w, dados.ErrInvalido{Motivo: motivo})
		return
	}
	s.gravarPlano(w, r, q, strings.Replace(texto, de, pedido.Para, 1), false)
}

// gravarPlano confere e guarda o plano e avisa a tela; `abrir` diz se ela
// passa a mostrar o plano (uma correção só atualiza o que já está à vista).
func (s *Servidor) gravarPlano(w http.ResponseWriter, r *http.Request, q quemAgente, texto string, abrir bool) {
	texto = strings.ReplaceAll(texto, "\r\n", "\n")
	motivo := ""
	switch {
	case strings.TrimSpace(texto) == "":
		motivo = "o plano está vazio"
	case len(texto) > sessoes.MaxPlano:
		motivo = fmt.Sprintf("o plano passa de %d KB", sessoes.MaxPlano>>10)
	case claudecode.Controle(strings.ReplaceAll(texto, "\t", " "), true):
		motivo = "o plano tem caracteres de controle ou não é texto UTF-8"
	}
	if motivo != "" {
		responderErro(w, dados.ErrInvalido{Motivo: motivo})
		return
	}
	if err := s.Banco.GravarPlano(r.Context(), q.ctx.ID, texto); err != nil {
		responderErro(w, err)
		return
	}
	s.Avisos.Publicar(q.perfil, map[string]any{"tipo": "agente.plano", "agente_id": q.ctx.ID, "tarefa_id": q.tarefa.ID, "abrir": abrir})
	responderJSON(w, map[string]any{"gravado": true})
}
