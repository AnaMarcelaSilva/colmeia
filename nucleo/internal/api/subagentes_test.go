//go:build unix

package api

import (
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
)

func TestSubagentesDoAgente(t *testing.T) {
	argumentos, _ := claudeQueAnota(t)
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	outra := t.TempDir()
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "api-pedidos", "caminho": outra})
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/projetos/2/tarefas", map[string]string{"titulo": "Outra"})
	for _, tarefa := range []string{"1", "2", "3"} {
		if status, r := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/"+tarefa+"/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"}); status != http.StatusOK {
			t.Fatalf("agente da tarefa %s: %d %v", tarefa, status, r)
		}
	}
	esperarAte(t, "os argumentos do claude", func() bool { return strings.Contains(lerArquivo(argumentos), "--settings") })
	token := lerArquivo(filepath.Join(servidor.DirCanal, "agentes", "1.token"))

	lista := func(quem, rota string) []any {
		t.Helper()
		status, r := pedirComo(t, quem, "GET", srv.URL+rota, nil)
		l, ok := r["subagentes"].([]any)
		if status != http.StatusOK || !ok {
			t.Fatalf("%s: %d %v", rota, status, r)
		}
		return l
	}
	if l := lista(tokenTela, "/v1/agentes/1/subagentes"); len(l) != 0 {
		t.Errorf("sem subagentes: %v", l)
	}

	_, conversa, err := servidor.arquivoDaConversa(t.Context(), 1)
	if err != nil || conversa == "" {
		t.Fatal(conversa, err)
	}
	pasta := sessoes.PastaDosSubagentes(conversa)
	if err := os.MkdirAll(pasta, 0o700); err != nil {
		t.Fatal(err)
	}
	agora := time.Now().Add(time.Second).UTC().Format(time.RFC3339)
	os.WriteFile(filepath.Join(pasta, "agent-a1.meta.json"), []byte(`{"agentType":"general-purpose","description":"Testando o carrossel"}`), 0o600)
	os.WriteFile(filepath.Join(pasta, "agent-a1.jsonl"), []byte(
		`{"isSidechain":true,"type":"user","message":{"content":"Teste o carrossel"},"timestamp":"`+agora+`"}`+"\n"+
			`{"isSidechain":true,"type":"assistant","message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash","input":{"command":"npm test"}}]},"timestamp":"`+agora+`"}`+"\n"), 0o600)

	l := lista(tokenTela, "/v1/agentes/1/subagentes")
	if len(l) != 1 {
		t.Fatalf("lista: %v", l)
	}
	a := l[0].(map[string]any)
	if a["id"] != "a1" || a["estado"] != "rodando" || a["descricao"] != "Testando o carrossel" || a["passo"].(map[string]any)["argumento"] != "npm test" || a["inicio"].(float64) == 0 {
		t.Errorf("subagente: %v", a)
	}
	if status, r := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/agentes/1/subagentes/a1", nil); status != http.StatusOK || len(r["mensagens"].([]any)) != 2 {
		t.Errorf("conversa: %d %v", status, r)
	}
	if status, _ := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/agentes/1/subagentes/a9", nil); status != http.StatusBadRequest {
		t.Errorf("subagente que não existe: %d", status)
	}

	// Pelo token do agente: os dele, os de outro do projeto e nenhum de fora.
	if l := lista(token, "/v1/agente/subagentes"); len(l) != 1 {
		t.Errorf("do agente: %v", l)
	}
	if l := lista(token, "/v1/agente/subagentes?agente=2"); len(l) != 0 {
		t.Errorf("de outro agente do projeto: %v", l)
	}
	if status, r := pedirComo(t, token, "GET", srv.URL+"/v1/agente/subagentes/a1?max=1", nil); status != http.StatusOK || len(r["mensagens"].([]any)) != 1 {
		t.Errorf("conversa pelo agente: %d %v", status, r)
	}
	for _, fora := range []string{"3", "99", "x"} {
		if status, r := pedirComo(t, token, "GET", srv.URL+"/v1/agente/subagentes?agente="+fora, nil); status != http.StatusBadRequest {
			t.Errorf("agente %s: %d %v", fora, status, r)
		}
	}
	if status, _ := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/agente/subagentes", nil); status != http.StatusUnauthorized {
		t.Errorf("com o token da tela: %d", status)
	}

	// Parado o agente, o subagente que estava no meio parou com ele.
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/agentes/1/parar", nil)
	esperarAte(t, "o subagente parar", func() bool {
		return lista(tokenTela, "/v1/agentes/1/subagentes")[0].(map[string]any)["estado"] == "parou"
	})
}
