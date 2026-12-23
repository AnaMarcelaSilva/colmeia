package mcp

import (
	"encoding/json"
	"fmt"
	"strings"
)

var propAgente = map[string]any{"type": "integer", "description": "O id de outro agente do mesmo projeto (opcional; sem ele, você)."}

// reler passa a resposta do núcleo para um tipo com os campos usados.
func reler(r map[string]any, destino any) {
	bruto, _ := json.Marshal(r)
	json.Unmarshal(bruto, destino)
}

type mensagemLida struct {
	Tipo, Texto, Nome, Argumento, Hora string
}

func (m mensagemLida) resumo() string {
	if m.Tipo == "ferramenta" {
		return strings.TrimSpace(m.Nome + " " + m.Argumento)
	}
	return m.Texto
}

// listaDeSubagentes escreve uma linha por subagente: gasta menos do contexto
// do agente que o JSON, e o tempo já vem contado.
func listaDeSubagentes(r map[string]any) string {
	var l struct {
		Agora      int64
		Subagentes []struct {
			ID, Tipo, Descricao, Estado string
			Inicio, Ultima              int64
			Ferramentas                 int
			Passo                       *mensagemLida
		}
	}
	reler(r, &l)
	if len(l.Subagentes) == 0 {
		return "Nenhum subagente nesta conversa."
	}
	var b strings.Builder
	for _, s := range l.Subagentes {
		fmt.Fprintf(&b, "%s · %s (%s) · ", s.ID, s.Descricao, s.Tipo)
		if s.Estado == "rodando" {
			fmt.Fprintf(&b, "rodando há %s · sem novidade há %s", tempo(l.Agora-s.Inicio), tempo(l.Agora-s.Ultima))
		} else {
			estado := map[string]string{"terminou": "terminou", "parou": "parou antes do fim", "erro": "deu erro"}[s.Estado]
			fmt.Fprintf(&b, "%s, levou %s", estado, tempo(s.Ultima-s.Inicio))
		}
		fmt.Fprintf(&b, " · %d ferramentas", s.Ferramentas)
		if s.Passo != nil {
			fmt.Fprintf(&b, " · último passo: %s", s.Passo.resumo())
		}
		b.WriteString("\n")
	}
	return strings.TrimSpace(b.String())
}

// Quanto de cada mensagem vai para quem lê a conversa de outro.
const maxMensagemLida = 4000

func conversaEmTexto(r map[string]any) string {
	var l struct{ Mensagens []mensagemLida }
	reler(r, &l)
	if len(l.Mensagens) == 0 {
		return "A conversa ainda está vazia."
	}
	quem := map[string]string{"voce": "pedido", "agente": "subagente", "ferramenta": "ferramenta"}
	linhas := make([]string, 0, len(l.Mensagens))
	for _, m := range l.Mensagens {
		t := m.resumo()
		if r := []rune(t); len(r) > maxMensagemLida {
			t = string(r[:maxMensagemLida]) + "… (cortado)"
		}
		linhas = append(linhas, fmt.Sprintf("[%s] %s: %s", m.Hora, quem[m.Tipo], t))
	}
	return strings.Join(linhas, "\n")
}

func tempo(segundos int64) string {
	switch {
	case segundos < 60:
		return "menos de 1 min"
	case segundos < 3600:
		return fmt.Sprintf("%d min", segundos/60)
	}
	return fmt.Sprintf("%dh%02d", segundos/3600, segundos%3600/60)
}
