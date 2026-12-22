package api

import (
	"errors"
	"net/http"
	"path/filepath"
	"strconv"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/diagrama"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
)

func (s *Servidor) rotasDiagramas(mux *http.ServeMux) {
	mux.HandleFunc("POST /v1/diagramas", s.desenharDiagrama)
}

// desenho é o desenhista dos diagramas (o Chrome sem janela sobe no primeiro pedido).
func (s *Servidor) desenho() *diagrama.Desenho {
	s.muDesenho.Lock()
	defer s.muDesenho.Unlock()
	if s.Diagramas == nil {
		s.Diagramas = &diagrama.Desenho{Desenhista: &navegador.Desenhista{Dir: filepath.Join(s.DirDados, "navegador", "desenho")}}
	}
	return s.Diagramas
}

// desenharDiagrama: o PNG de um diagrama (mermaid, PlantUML ou draw.io), em
// dobro; o tamanho em pixels da página vai em X-Largura e X-Altura. O
// erro de quem desenhou (sintaxe, PlantUML ausente) volta em 422 com a frase.
func (s *Servidor) desenharDiagrama(w http.ResponseWriter, r *http.Request) {
	var pedido diagrama.Pedido
	if err := lerAte(r, &pedido, diagrama.MaxTexto+(64<<10)); err != nil {
		responderErro(w, err)
		return
	}
	img, err := s.desenho().Desenhar(r.Context(), pedido)
	if err != nil {
		var de navegador.ErrDesenho
		switch {
		case errors.As(err, &de):
			responderStatus(w, http.StatusUnprocessableEntity, map[string]any{"erro": de.Motivo})
		case errors.Is(err, diagrama.ErrLingua), errors.Is(err, diagrama.ErrSemPlantUML), errors.Is(err, diagrama.ErrGrande),
			errors.Is(err, navegador.ErrSemNavegador), errors.Is(err, navegador.ErrPaginaGrande):
			responderStatus(w, http.StatusUnprocessableEntity, map[string]any{"erro": err.Error()})
		default:
			responderStatus(w, http.StatusInternalServerError, map[string]any{"erro": "O diagrama não foi desenhado: " + err.Error()})
		}
		return
	}
	w.Header().Set("Content-Type", "image/png")
	w.Header().Set("X-Largura", strconv.Itoa(img.Largura))
	w.Header().Set("X-Altura", strconv.Itoa(img.Altura))
	w.Write(img.PNG)
}
