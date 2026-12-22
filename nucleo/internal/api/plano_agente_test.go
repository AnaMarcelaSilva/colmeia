//go:build unix

package api

import (
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
)

func TestAgenteMostraOPlanoNaTela(t *testing.T) {
	argumentos, _ := claudeQueAnota(t)
	srv, servidor := servidorComAgentes(t)
	pasta := montarTarefas(t, srv.URL)
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	esperarAte(t, "os argumentos do claude", func() bool { return strings.Contains(lerArquivo(argumentos), "--settings") })
	dir := filepath.Join(servidor.DirCanal, "agentes")
	token := lerArquivo(filepath.Join(dir, "1.token"))

	// O painel dividido do Claude Code fica desligado: o plano abre na Colmeia.
	var settings struct {
		Plugins map[string]bool `json:"enabledPlugins"`
	}
	json.Unmarshal([]byte(lerArquivo(filepath.Join(dir, "1.settings.json"))), &settings)
	if ligado, dito := settings.Plugins["cc-plugin-plan@builtin"]; !dito || ligado {
		t.Errorf("enabledPlugins: %v", settings.Plugins)
	}

	rota, daTela := srv.URL+"/v1/agente/plano", srv.URL+"/v1/agentes/1/plano"
	if status, _ := pedirComo(t, tokenTela, "PUT", rota, map[string]string{"texto": "# Cupom"}); status != http.StatusUnauthorized {
		t.Errorf("com o token da tela: %d", status)
	}
	if _, r := pedirComo(t, token, "GET", rota, nil); r["texto"] != "" {
		t.Errorf("sem plano: %v", r)
	}
	eventos := ouvirComo(t, tokenTela, srv.URL, "1")
	if status, r := pedirComo(t, token, "PUT", rota, map[string]string{"texto": "# Cupom\r\n1. limitar\n2. testar\n\tcodigo"}); status != http.StatusOK {
		t.Fatalf("mostrar: %d %v", status, r)
	}
	m := eventos.esperar("agente.plano", func(m map[string]any) bool { return m["tipo"] == "agente.plano" })
	if m["agente_id"] != 1.0 || m["tarefa_id"] != 1.0 || m["abrir"] != true {
		t.Errorf("evento: %v", m)
	}
	if _, r := pedirComo(t, tokenTela, "GET", daTela, nil); r["tem"] != true || r["texto"] != "# Cupom\n1. limitar\n2. testar\n\tcodigo" || r["quando"] == "" {
		t.Errorf("na tela: %v", r)
	}

	// A correção troca um trecho e não abre a tela de novo.
	if status, r := pedirComo(t, token, "PATCH", rota, map[string]string{"de": "1. limitar", "para": "1. limitar ao subtotal"}); status != http.StatusOK {
		t.Fatalf("atualizar: %d %v", status, r)
	}
	eventos.esperar("a correção", func(m map[string]any) bool { return m["tipo"] == "agente.plano" && m["abrir"] == false })
	if _, r := pedirComo(t, token, "GET", rota, nil); !strings.Contains(r["texto"].(string), "limitar ao subtotal\n2.") {
		t.Errorf("corrigido: %v", r)
	}
	for nome, c := range map[string]struct {
		metodo string
		corpo  any
	}{
		"trecho que não existe": {"PATCH", map[string]string{"de": "outra coisa", "para": "x"}},
		"trecho repetido":       {"PATCH", map[string]string{"de": "ta", "para": "x"}},
		"trecho vazio":          {"PATCH", map[string]string{"de": "", "para": "x"}},
		"plano vazio":           {"PUT", map[string]string{"texto": " \n"}},
		"texto e caminho":       {"PUT", map[string]string{"texto": "a", "caminho": "a.md"}},
		"fora da pasta":         {"PUT", map[string]string{"caminho": "../segredo.md"}},
		"controle":              {"PUT", map[string]string{"texto": "a\x1b[31m"}},
		"grande":                {"PUT", map[string]string{"texto": strings.Repeat("a", sessoes.MaxPlano+1)}},
		"campo desconhecido":    {"PUT", map[string]string{"texto": "a", "agente": "2"}},
	} {
		if status, r := pedirComo(t, token, c.metodo, rota, c.corpo); status != http.StatusBadRequest {
			t.Errorf("%s: %d %v", nome, status, r)
		}
	}

	// Um .md que já existe aparece sem ser alterado.
	arquivo := filepath.Join(pasta, "plano.md")
	if err := os.WriteFile(arquivo, []byte("# Do arquivo"), 0o600); err != nil {
		t.Fatal(err)
	}
	if status, r := pedirComo(t, token, "PUT", rota, map[string]string{"caminho": "plano.md"}); status != http.StatusOK {
		t.Fatalf("do arquivo: %d %v", status, r)
	}
	if _, r := pedirComo(t, tokenTela, "GET", daTela, nil); r["texto"] != "# Do arquivo" || lerArquivo(arquivo) != "# Do arquivo" {
		t.Errorf("do arquivo: %v", r)
	}

	// O plano some com o agente.
	pedirComo(t, tokenTela, "DELETE", srv.URL+"/v1/agentes/1", nil)
	if texto, _, err := servidor.Banco.Plano(t.Context(), 1); err != nil || texto != "" {
		t.Errorf("depois de remover: %q %v", texto, err)
	}
}
