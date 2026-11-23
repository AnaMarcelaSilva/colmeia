//go:build unix

package api

import (
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// A aba Arquivos do projeto usa a pasta dele, com as mesmas respostas da
// tarefa: numa pasta sem git a listagem, a leitura e a busca por nome
// funcionam, e o que precisa do git (texto e mudanças) responde o mesmo
// erro de sempre; num repositório, tudo funciona.
func TestArquivosDoProjeto(t *testing.T) {
	srv, _ := servidorComAgentes(t)
	pasta := montarTarefas(t, srv.URL)
	escrever := func(raiz, nome, conteudo string) {
		t.Helper()
		caminho := filepath.Join(raiz, nome)
		os.MkdirAll(filepath.Dir(caminho), 0o700)
		if err := os.WriteFile(caminho, []byte(conteudo), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	escrever(pasta, "src/pedidos.go", "package src\n\n// Total soma os pedidos da loja.\nfunc Total() int { return 1 }\n")
	escrever(pasta, "LEIAME.md", "# Loja de exemplo\n")

	status, lista := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/1/arquivos", nil)
	if status != http.StatusOK || lista["pasta"] != pasta {
		t.Fatalf("listagem: %d %v", status, lista)
	}
	nomes := []string{}
	for _, e := range lista["entradas"].([]any) {
		nomes = append(nomes, fmt.Sprint(e.(map[string]any)["nome"]))
	}
	if strings.Join(nomes, ",") != "src,LEIAME.md" && strings.Join(nomes, ",") != "LEIAME.md,src" {
		t.Errorf("entradas: %v", nomes)
	}
	if _, sub := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/1/arquivos?caminho=src", nil); len(sub["entradas"].([]any)) != 1 {
		t.Errorf("listagem de src: %v", sub)
	}

	status, previa := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/1/arquivo?caminho=src/pedidos.go", nil)
	if status != http.StatusOK || previa["tipo"] != "texto" || !strings.Contains(fmt.Sprint(previa["texto"]), "func Total()") {
		t.Fatalf("leitura: %d %v", status, previa)
	}
	if status, _ := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/1/arquivo?caminho=../fora.txt", nil); status != http.StatusBadRequest {
		t.Errorf("caminho fora da pasta: %d", status)
	}

	status, busca := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/1/arquivos/busca?termo=pedidos", nil)
	achados, _ := busca["arquivos"].([]any)
	if status != http.StatusOK || len(achados) != 1 || achados[0].(map[string]any)["caminho"] != "src/pedidos.go" {
		t.Fatalf("busca por nome: %d %v", status, busca)
	}

	// Sem git: o mesmo erro que a tarefa da mesma pasta responde.
	for _, rota := range []string{"arquivos/texto?termo=Total", "mudancas"} {
		_, daTarefa := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/"+rota, nil)
		status, doProjeto := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/1/"+rota, nil)
		if status != http.StatusBadRequest || doProjeto["erro"] == nil || doProjeto["erro"] != daTarefa["erro"] {
			t.Errorf("%s sem git: %d %v (tarefa: %v)", rota, status, doProjeto, daTarefa)
		}
	}
	if status, _ := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/99/arquivos", nil); status != http.StatusNotFound {
		t.Errorf("projeto que não existe: %d", status)
	}

	// Um projeto com git: a busca no texto e as mudanças contra a main.
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("sem git nesta máquina")
	}
	repo := t.TempDir()
	git := func(args ...string) {
		t.Helper()
		cmd := exec.Command("git", append([]string{"-C", repo, "-c", "user.email=teste@exemplo", "-c", "user.name=Teste"}, args...)...)
		if saida, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, saida)
		}
	}
	git("init", "-q", "-b", "main")
	escrever(repo, "src/estoque.go", "package src\n\nfunc Saldo() int { return 0 }\n")
	git("add", ".")
	git("commit", "-q", "-m", "primeiro")
	escrever(repo, "src/estoque.go", "package src\n\nfunc Saldo() int { return 3 }\n")
	if status, p := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "estoque", "caminho": repo}); status != http.StatusOK || p["tipo"] != "git" {
		t.Fatalf("projeto com git: %d %v", status, p)
	}
	status, texto := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/2/arquivos/texto?termo=Saldo", nil)
	if achados, _ := texto["achados"].([]any); status != http.StatusOK || len(achados) != 1 {
		t.Fatalf("busca no texto: %d %v", status, texto)
	}
	status, mudancas := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/2/mudancas", nil)
	arquivos, _ := mudancas["arquivos"].([]any)
	if status != http.StatusOK || mudancas["base"] != "main" || len(arquivos) != 1 || arquivos[0].(map[string]any)["caminho"] != "src/estoque.go" {
		t.Fatalf("mudanças: %d %v", status, mudancas)
	}
	status, diff := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/projetos/2/mudancas/arquivo?caminho=src/estoque.go", nil)
	if status != http.StatusOK || !strings.Contains(fmt.Sprint(diff), "return 3") {
		t.Fatalf("diff: %d %v", status, diff)
	}
}
