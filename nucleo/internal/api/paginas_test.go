//go:build unix

package api

import (
	"bytes"
	"image/png"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"testing"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
)

func pedirBytesComo(t *testing.T, token, metodo, url string) (int, http.Header, []byte) {
	t.Helper()
	req, _ := http.NewRequest(metodo, url, nil)
	req.Header.Set("Authorization", "Bearer "+token)
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	corpo, _ := io.ReadAll(res.Body)
	return res.StatusCode, res.Header, corpo
}

func TestPaginasPublicadas(t *testing.T) {
	claudeQueAnota(t)
	srv, servidor := servidorComAgentes(t)
	pasta := montarTarefas(t, srv.URL)
	html := "<!doctype html><html><body style='margin:0;background:#0b1020;color:#fff'><h1>Arquitetura do checkout</h1><div style='height:1200px'></div></body></html>"
	os.WriteFile(filepath.Join(pasta, "explica.html"), []byte(html), 0o600)
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	token := lerArquivo(filepath.Join(servidor.DirCanal, "agentes", "1.token"))

	// Pelo caminho da pasta e pelo texto; de fora da pasta, não.
	status, r := pedirComo(t, token, "POST", srv.URL+"/v1/agente/paginas", map[string]any{"titulo": "Arquitetura do checkout", "caminho": "explica.html"})
	if status != http.StatusOK || r["id"] != 1.0 {
		t.Fatalf("publicar pelo caminho: %d %v", status, r)
	}
	if status, r := pedirComo(t, token, "POST", srv.URL+"/v1/agente/paginas", map[string]any{"titulo": "x", "caminho": "../fora.html"}); status != http.StatusBadRequest {
		t.Errorf("fora da pasta: %d %v", status, r)
	}
	if status, r := pedirComo(t, token, "POST", srv.URL+"/v1/agente/paginas", map[string]any{"titulo": "x", "html": "só texto"}); status != http.StatusBadRequest {
		t.Errorf("sem html: %d %v", status, r)
	}
	// O mesmo título troca a anterior.
	if status, r := pedirComo(t, token, "POST", srv.URL+"/v1/agente/paginas", map[string]any{"titulo": "Arquitetura do checkout", "html": html + "<!-- v2 -->"}); status != http.StatusOK {
		t.Fatalf("publicar pelo texto: %d %v", status, r)
	}
	status, lista := pedirListaComo(t, tokenTela, srv.URL+"/v1/tarefas/1/paginas")
	if status != http.StatusOK || len(lista) != 1 || lista[0]["id"] != 2.0 {
		t.Fatalf("lista: %d %v", status, lista)
	}
	// O HTML volta como texto, nunca como página.
	status, cab, corpo := pedirBytesComo(t, tokenTela, "GET", srv.URL+"/v1/paginas/2/html")
	if status != http.StatusOK || cab.Get("Content-Type") != "text/plain; charset=utf-8" || !bytes.Contains(corpo, []byte("v2")) {
		t.Errorf("html: %d %v", status, cab)
	}
	// Agente não lê pelas rotas do usuário.
	if status, _, _ := pedirBytesComo(t, token, "GET", srv.URL+"/v1/paginas/2/html"); status == http.StatusOK {
		t.Error("o agente leu a página pela rota do usuário")
	}

	if _, _, err := navegador.Encontrar(); err == nil && !testing.Short() && os.Getenv("COLMEIA_TESTE_NAVEGADOR") == "1" {
		status, cab, corpo := pedirBytesComo(t, tokenTela, "GET", srv.URL+"/v1/paginas/2/imagem?largura=800")
		if status != http.StatusOK || cab.Get("X-Largura") != "800" || cab.Get("X-Altura") == "" {
			t.Fatalf("imagem: %d %v %s", status, cab, corpo)
		}
		if _, err := png.DecodeConfig(bytes.NewReader(corpo)); err != nil {
			t.Fatal(err)
		}
		status, r := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/paginas/2/daily", nil)
		if status != http.StatusOK || r["anexo"] == nil {
			t.Fatalf("daily: %d %v", status, r)
		}
		// Levar de novo não duplica.
		if _, r2 := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/paginas/2/daily", nil); r2["anexo"] != r["anexo"] {
			t.Errorf("duplicou: %v %v", r, r2)
		}
		// No slide, o anexo é a página (com o título), e fechar fica guardado.
		if status, _ := pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/paginas/2", map[string]any{"fechada": true}); status != http.StatusOK {
			t.Fatalf("fechar: %d", status)
		}
		_, deck := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/perfis/1/apresentacao?tipo=daily", nil)
		achou := false
		slides, _ := deck["slides"].([]any)
		for _, sl := range slides {
			anexos, _ := sl.(map[string]any)["anexos"].([]any)
			for _, a := range anexos {
				a := a.(map[string]any)
				if a["id"] == r["anexo"] {
					achou = a["pagina"] == 2.0 && a["titulo"] == "Arquitetura do checkout" && a["fechada"] == true
				}
			}
		}
		if !achou {
			t.Errorf("o slide não marcou a página: %v", slides)
		}
		// Tirar da daily: o anexo sai e a página volta a não estar lá.
		if status, _ := pedirComo(t, tokenTela, "DELETE", srv.URL+"/v1/paginas/2/daily", nil); status != http.StatusOK {
			t.Fatalf("tirar: %d", status)
		}
		if _, lista := pedirListaComo(t, tokenTela, srv.URL+"/v1/tarefas/1/paginas"); lista[0]["anexo_id"] != nil {
			t.Errorf("continua na daily: %v", lista)
		}
	}

	if status, _, _ := pedirBytesComo(t, tokenTela, "DELETE", srv.URL+"/v1/paginas/2"); status != http.StatusOK {
		t.Fatalf("remover: %d", status)
	}
	if _, lista := pedirListaComo(t, tokenTela, srv.URL+"/v1/tarefas/1/paginas"); len(lista) != 0 {
		t.Errorf("ficou: %v", lista)
	}
}
