//go:build unix

package api

import (
	"bytes"
	"encoding/json"
	"image/png"
	"net/http"
	"os"
	"testing"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
)

func TestDiagramaPelaAPI(t *testing.T) {
	srv := servidorComDados(t)
	// Língua que não é diagrama: 422 com a frase.
	if status, r := pedir(t, "POST", srv.URL+"/v1/diagramas", map[string]any{"lingua": "go", "texto": "x"}); status != http.StatusUnprocessableEntity || r["erro"] == nil {
		t.Fatalf("língua estranha: %d %v", status, r)
	}
	// Como em navegador_test: o Chrome de verdade só com COLMEIA_TESTE_NAVEGADOR=1
	// (no CI do Linux ele não sobe com a sandbox).
	if testing.Short() || os.Getenv("COLMEIA_TESTE_NAVEGADOR") != "1" {
		t.Skip("defina COLMEIA_TESTE_NAVEGADOR=1 para desenhar num Chrome de verdade")
	}
	if _, _, err := navegador.Encontrar(); err != nil {
		t.Skip("sem Chrome")
	}
	corpo, _ := json.Marshal(map[string]any{"lingua": "mermaid", "texto": "flowchart LR\n  A --> B", "tema": "claro", "largura": 600})
	resp, err := http.Post(srv.URL+"/v1/diagramas", "application/json", bytes.NewReader(corpo))
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 || resp.Header.Get("Content-Type") != "image/png" || resp.Header.Get("X-Largura") == "" {
		t.Fatalf("resposta: %d %v", resp.StatusCode, resp.Header)
	}
	if _, err := png.DecodeConfig(resp.Body); err != nil {
		t.Fatal(err)
	}
	// Erro de sintaxe: 422 com a mensagem do mermaid.
	if status, r := pedir(t, "POST", srv.URL+"/v1/diagramas", map[string]any{"lingua": "mermaid", "texto": "flowchart LR\n  A -->"}); status != http.StatusUnprocessableEntity {
		t.Fatalf("sintaxe: %d %v", status, r)
	}
}
