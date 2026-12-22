//go:build unix

package api

import (
	"bytes"
	"context"
	"encoding/json"
	"image"
	"image/png"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/canal"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
)

// ouvinte lê o WebSocket de eventos de um perfil.
type ouvinte struct {
	t    *testing.T
	conn *websocket.Conn
	ctx  context.Context
}

func ouvir(t *testing.T, url string, perfil string) *ouvinte {
	t.Helper()
	return ouvirComo(t, "", url, perfil)
}

// ouvirComo abre os eventos com o token (num servidor com o canal na frente).
func ouvirComo(t *testing.T, token, url string, perfil string) *ouvinte {
	t.Helper()
	ctx, cancelar := context.WithTimeout(context.Background(), 15*time.Second)
	t.Cleanup(cancelar)
	var opcoes *websocket.DialOptions
	if token != "" {
		opcoes = &websocket.DialOptions{HTTPHeader: http.Header{"Authorization": {"Bearer " + token}}}
	}
	conn, _, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(url, "http")+"/v1/perfis/"+perfil+"/eventos", opcoes)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { conn.CloseNow() })
	o := &ouvinte{t, conn, ctx}
	if m := o.proxima(); m["tipo"] != "ola" {
		t.Fatalf("primeira mensagem: %v", m)
	}
	return o
}

func (o *ouvinte) proxima() map[string]any {
	o.t.Helper()
	_, bruto, err := o.conn.Read(o.ctx)
	if err != nil {
		o.t.Fatalf("lendo eventos: %v", err)
	}
	var m map[string]any
	json.Unmarshal(bruto, &m)
	return m
}

// esperar lê até chegar uma mensagem que satisfaça `ok`.
func (o *ouvinte) esperar(descricao string, ok func(map[string]any) bool) map[string]any {
	o.t.Helper()
	for {
		_, bruto, err := o.conn.Read(o.ctx)
		if err != nil {
			o.t.Fatalf("esperando %s: %v", descricao, err)
		}
		var m map[string]any
		json.Unmarshal(bruto, &m)
		if ok(m) {
			return m
		}
	}
}

func coluna(tipo, col, origem string) func(map[string]any) bool {
	return func(m map[string]any) bool {
		t, _ := m["tarefa"].(map[string]any)
		return m["tipo"] == tipo && t["coluna"] == col && (origem == "" || m["origem"] == origem)
	}
}

func estado(e string) func(map[string]any) bool {
	return func(m map[string]any) bool { return m["tipo"] == "agente.estado" && m["estado"] == e }
}

func TestEventosChegamSoAoPerfilCerto(t *testing.T) {
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Pessoal"})
	um := ouvir(t, srv.URL, "1")
	dois := ouvir(t, srv.URL, "2")
	// O que a tela manda por aqui é ignorado, e a conexão segue.
	um.conn.Write(um.ctx, websocket.MessageText, []byte(`{"tipo":"tarefa.removida","tarefa_id":1}`))

	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "clientes", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Analisar"})
	if m := um.proxima(); m["tipo"] != "projeto.criado" {
		t.Errorf("primeiro evento do perfil 1: %v", m)
	}
	m := um.proxima()
	if tarefa, _ := m["tarefa"].(map[string]any); m["tipo"] != "tarefa.criada" || tarefa["titulo"] != "Analisar" || m["seq"] == nil {
		t.Errorf("tarefa criada: %v", m)
	}
	// O perfil 2 só recebe o que é dele.
	pedir(t, "POST", srv.URL+"/v1/perfis/2/workspaces", map[string]string{"nome": "Casa"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/2/projetos", map[string]string{"nome": "notas", "caminho": t.TempDir()})
	if m := dois.proxima(); m["tipo"] != "projeto.criado" {
		t.Errorf("o perfil 2 recebeu %v", m)
	}

	// O retrato do quadro traz o seq: o que veio antes dele já está dentro.
	resposta, _ := http.Get(srv.URL + "/v1/perfis/1/quadro")
	var quadro struct {
		Seq      float64
		Projetos []map[string]any
		Tarefas  []map[string]any
		Agentes  []map[string]any
	}
	json.NewDecoder(resposta.Body).Decode(&quadro)
	resposta.Body.Close()
	if len(quadro.Projetos) != 1 || len(quadro.Tarefas) != 1 || quadro.Seq < m["seq"].(float64) {
		t.Errorf("quadro: %+v", quadro)
	}
}

func TestEventosExigemTokenEOrigemLocal(t *testing.T) {
	banco := servidorComDados(t)
	pedir(t, "POST", banco.URL+"/v1/perfis", map[string]string{"nome": "P"})
	srv := httptest.NewServer(canal.ExigirToken("segredo", http.NotFoundHandler()))
	t.Cleanup(srv.Close)
	ctx, cancelar := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancelar()
	if _, resposta, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http")+"/v1/perfis/1/eventos", nil); err == nil || resposta.StatusCode != http.StatusUnauthorized {
		t.Errorf("sem token: %v", err)
	}
	// Uma página de outro site não abre o WebSocket, mesmo com o token.
	cabecalho := http.Header{"Origin": {"https://site-qualquer.example"}}
	_, resposta, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(banco.URL, "http")+"/v1/perfis/1/eventos", &websocket.DialOptions{HTTPHeader: cabecalho})
	if err == nil || resposta.StatusCode != http.StatusForbidden {
		t.Errorf("Origin de fora: %v", err)
	}
}

// claudeFalso põe no PATH um "claude" que responde a cada linha depois de um tempo.
func claudeFalso(t *testing.T) {
	t.Helper()
	bin := t.TempDir()
	script := "#!/bin/sh\necho pronto\nwhile read linha; do sleep 0.3; echo \"fazendo $linha\"; done\n"
	if err := os.WriteFile(filepath.Join(bin, "claude"), []byte(script), 0o700); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	t.Setenv("CLAUDE_CONFIG_DIR", t.TempDir())
}

func TestCartaoAndaSozinhoComOAgente(t *testing.T) {
	claudeFalso(t)
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "clientes", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Analisar"})
	eventos := ouvir(t, srv.URL, "1")

	status, agente := pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	if status != http.StatusOK || agente["estado"] != "trabalhando" {
		t.Fatalf("criar agente: %d %v", status, agente)
	}
	eventos.esperar("agente.iniciou", func(m map[string]any) bool { return m["tipo"] == "agente.iniciou" })
	// Começou num cartão do Backlog: a tarefa vai para Trabalhando sozinha.
	eventos.esperar("tarefa em trabalhando", coluna("tarefa.atualizada", "trabalhando", "automatico"))
	// Em silêncio, o Claude Code espera você: o cartão vai para Aguardando.
	m := eventos.esperar("agente aguardando", estado("aguardando"))
	if m["motivo"] != "esperando resposta" || m["desde_hora"] == "" {
		t.Errorf("estado aguardando: %v", m)
	}
	eventos.esperar("tarefa aguardando", coluna("tarefa.atualizada", "aguardando", "automatico"))

	// Você responde; ele volta a trabalhar e o cartão volta junto.
	ctx, cancelar := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancelar()
	terminal, _, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(srv.URL, "http")+"/v1/agentes/1/terminal", nil)
	if err != nil {
		t.Fatal(err)
	}
	defer terminal.CloseNow()
	terminal.Write(ctx, websocket.MessageBinary, []byte("isso\r"))
	eventos.esperar("agente trabalhando", estado("trabalhando"))
	eventos.esperar("tarefa de volta", coluna("tarefa.atualizada", "trabalhando", "automatico"))

	// Você move o cartão: o núcleo não desfaz.
	pedir(t, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "revisao"})
	// O agente pode voltar a esperar antes ou depois de a mudança chegar.
	suaMudanca, aguardando := coluna("tarefa.atualizada", "revisao", "voce"), estado("aguardando")
	viu := [2]bool{}
	eventos.esperar("sua mudança e o agente aguardando de novo", func(m map[string]any) bool {
		viu[0] = viu[0] || suaMudanca(m)
		viu[1] = viu[1] || aguardando(m)
		return viu[0] && viu[1]
	})
	terminal.Write(ctx, websocket.MessageBinary, []byte("mais\r"))
	eventos.esperar("agente trabalhando de novo", estado("trabalhando"))
	if _, lista := pedirLista(t, srv.URL+"/v1/projetos/1/tarefas"); lista[0]["coluna"] != "revisao" || lista[0]["coluna_auto"] != false {
		t.Errorf("o núcleo mexeu num cartão que você moveu: %v", lista[0])
	}

	// Removido pela Colmeia: terminou, sem erro.
	pedir(t, "DELETE", srv.URL+"/v1/agentes/1", nil)
	m = eventos.esperar("agente.terminou", func(m map[string]any) bool { return m["tipo"] == "agente.terminou" })
	fim, _ := m["fim"].(map[string]any)
	if fim["motivo"] != "removido" || fim["erro"] != false {
		t.Errorf("fim do agente removido: %v", m)
	}
	// O fim traz o momento completo e o dia local, além da hora.
	em, err := time.Parse(time.RFC3339Nano, fim["em"].(string))
	if err != nil || time.Since(em) > time.Minute || fim["data"] != em.Local().Format("2006-01-02") || fim["hora"] != em.Local().Format("15:04") {
		t.Errorf("data do fim: %v", fim)
	}
}

func TestAgenteQueFalhaApareceComErro(t *testing.T) {
	bin := t.TempDir()
	os.WriteFile(filepath.Join(bin, "codex"), []byte("#!/bin/sh\nexit 3\n"), 0o700)
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "clientes", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Analisar"})
	eventos := ouvir(t, srv.URL, "1")
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "codex", "papel": "dev"})
	m := eventos.esperar("agente.terminou", func(m map[string]any) bool { return m["tipo"] == "agente.terminou" })
	fim, _ := m["fim"].(map[string]any)
	if fim["erro"] != true || fim["codigo"] != 3.0 || fim["texto"] != "Codex (dev) parou com erro (código 3)" {
		t.Errorf("fim com erro: %v", m)
	}
	// Ao reabrir a tela, o erro vem no retrato do quadro.
	resposta, _ := http.Get(srv.URL + "/v1/perfis/1/quadro")
	var quadro struct{ Agentes []map[string]any }
	json.NewDecoder(resposta.Body).Decode(&quadro)
	resposta.Body.Close()
	if fim, _ := quadro.Agentes[0]["ultimo_fim"].(map[string]any); fim["erro"] != true {
		t.Errorf("quadro sem o último fim: %v", quadro.Agentes)
	}
}

func pngPequeno(t *testing.T) []byte {
	var b bytes.Buffer
	png.Encode(&b, image.NewRGBA(image.Rect(0, 0, 4, 3)))
	return b.Bytes()
}

func TestAnexos(t *testing.T) {
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "clientes", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Analisar"})
	enviar := func(url, tipo string, corpo []byte) (int, map[string]any) {
		r, _ := http.NewRequest("POST", url, bytes.NewReader(corpo))
		r.Header.Set("Content-Type", tipo)
		resposta, err := http.DefaultClient.Do(r)
		if err != nil {
			t.Fatal(err)
		}
		defer resposta.Body.Close()
		var m map[string]any
		json.NewDecoder(resposta.Body).Decode(&m)
		return resposta.StatusCode, m
	}
	if status, _ := enviar(srv.URL+"/v1/tarefas/1/anexos?origem=captura", "text/plain", pngPequeno(t)); status != http.StatusBadRequest {
		t.Errorf("sem image/png: %d", status)
	}
	if status, _ := enviar(srv.URL+"/v1/tarefas/1/anexos?origem=inventada", "image/png", pngPequeno(t)); status != http.StatusBadRequest {
		t.Errorf("origem inventada: %d", status)
	}
	if status, _ := enviar(srv.URL+"/v1/tarefas/1/anexos?origem=captura", "image/png", []byte("não é png")); status != http.StatusBadRequest {
		t.Errorf("corpo que não é PNG: %d", status)
	}
	status, anexo := enviar(srv.URL+"/v1/tarefas/1/anexos?origem=captura&legenda=tela", "image/png", pngPequeno(t))
	if status != http.StatusOK || anexo["largura"] != 4.0 {
		t.Fatalf("anexar: %d %v", status, anexo)
	}
	resposta, _ := http.Get(srv.URL + "/v1/anexos/1")
	conteudo, _ := io.ReadAll(resposta.Body)
	resposta.Body.Close()
	if resposta.Header.Get("Content-Type") != "image/png" || resposta.Header.Get("X-Content-Type-Options") != "nosniff" || !bytes.HasPrefix(conteudo, []byte("\x89PNG")) {
		t.Errorf("ler anexo: %v", resposta.Header)
	}
	if status, _ := pedir(t, "DELETE", srv.URL+"/v1/anexos/1", nil); status != http.StatusOK {
		t.Errorf("remover: %d", status)
	}
	if _, err := os.Stat(anexo["caminho"].(string)); !os.IsNotExist(err) {
		t.Error("o arquivo do anexo removido ficou no disco")
	}
	if resposta, _ := http.Get(srv.URL + "/v1/anexos/1"); resposta.StatusCode != http.StatusNotFound {
		t.Errorf("anexo removido: %d", resposta.StatusCode)
	}
}

func TestEncerrarPelaApi(t *testing.T) {
	encerrou := make(chan struct{})
	srv := httptest.NewServer((&Servidor{Versao: "teste", AoEncerrar: func() { close(encerrou) }}).Rotas())
	t.Cleanup(srv.Close)
	if status, _ := pedir(t, "POST", srv.URL+"/v1/encerrar", nil); status != http.StatusAccepted {
		t.Errorf("encerrar: %d", status)
	}
	select {
	case <-encerrou:
	case <-time.After(2 * time.Second):
		t.Error("o núcleo não foi encerrado")
	}
}

func TestLinhaDoTempoEResumos(t *testing.T) {
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "clientes", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Analisar"})
	pedir(t, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "concluido"})

	status, linha := pedir(t, "GET", srv.URL+"/v1/perfis/1/linha-do-tempo", nil)
	dias, _ := linha["dias"].([]any)
	if status != http.StatusOK || len(dias) != 1 {
		t.Fatalf("linha do tempo: %d %v", status, linha)
	}
	// A frase da reunião (montada, sem agente) pode entrar logo depois, na
	// daily e na sprint: até dois itens antes do concluir.
	itens := dias[0].(map[string]any)["itens"].([]any)
	concluiu := false
	for _, item := range itens[:min(3, len(itens))] {
		concluiu = concluiu || item.(map[string]any)["texto"] == "Concluiu “Analisar”." && item.(map[string]any)["tipo"] == "concluiu"
	}
	if !concluiu {
		t.Errorf("itens mais novos: %v", itens)
	}
	// Paginação: uma página de 1 aponta para a próxima.
	if _, pagina := pedir(t, "GET", srv.URL+"/v1/perfis/1/linha-do-tempo?limite=1", nil); pagina["proximo"] == 0.0 {
		t.Errorf("página de 1 sem próxima: %v", pagina)
	}
	hoje := time.Now().Format("2006-01-02")
	for _, ruim := range []string{
		"/v1/perfis/1/linha-do-tempo?limite=0",
		"/v1/perfis/1/linha-do-tempo?limite=501",
		"/v1/perfis/1/linha-do-tempo?de=01/09/2026&ate=" + hoje,
		"/v1/perfis/1/resumo?tipo=sprint&de=2026-01-01&ate=2026-06-30",
		"/v1/perfis/1/resumo?tipo=sprint&de=2026-09-10&ate=2026-09-01",
		"/v1/perfis/1/resumo?tipo=semanal",
	} {
		if status, _ := pedir(t, "GET", srv.URL+ruim, nil); status != http.StatusBadRequest {
			t.Errorf("%s: status %d, esperado 400", ruim, status)
		}
	}
	if status, _ := pedir(t, "GET", srv.URL+"/v1/perfis/1/linha-do-tempo?projeto=99", nil); status != http.StatusNotFound {
		t.Errorf("projeto de fora: %d", status)
	}
	status, daily := pedir(t, "GET", srv.URL+"/v1/perfis/1/resumo?tipo=daily", nil)
	if texto, _ := daily["texto"].(string); status != http.StatusOK || !strings.HasPrefix(texto, "Hoje: já concluí Analisar") {
		t.Errorf("daily: %d %v", status, daily)
	}
	if status, sprint := pedir(t, "GET", srv.URL+"/v1/perfis/1/resumo?tipo=sprint&ultimos=7", nil); status != http.StatusOK || sprint["ate"] != time.Now().Format("02/01/2006") {
		t.Errorf("sprint dos últimos 7 dias: %d %v", status, sprint["ate"])
	}
	if status, _ := pedir(t, "GET", srv.URL+"/v1/perfis/1/resumo?tipo=sprint&ultimos=93", nil); status != http.StatusBadRequest {
		t.Errorf("93 dias: %d", status)
	}
	resposta, _ := http.Get(srv.URL + "/v1/perfis/1/resumo?tipo=sprint&de=" + hoje + "&ate=" + hoje + "&formato=markdown")
	md, _ := io.ReadAll(resposta.Body)
	resposta.Body.Close()
	if resposta.Header.Get("Content-Type") != "text/markdown; charset=utf-8" || !strings.Contains(string(md), "- Analisar (") {
		t.Errorf("sprint em markdown: %s", md)
	}
}

func TestTerminalComumNaoTiraDoBacklog(t *testing.T) {
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "clientes", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Analisar"})
	eventos := ouvir(t, srv.URL, "1")
	if status, _ := pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "shell", "papel": "dev"}); status != http.StatusOK {
		t.Fatalf("criar terminal: %d", status)
	}
	eventos.esperar("agente.iniciou", func(m map[string]any) bool { return m["tipo"] == "agente.iniciou" })
	if _, lista := pedirLista(t, srv.URL+"/v1/projetos/1/tarefas"); lista[0]["coluna"] != "backlog" {
		t.Errorf("um terminal aberto tirou a tarefa do Backlog: %v", lista[0])
	}
}

// claudeQueSai é um "claude" que espera você e sai com 0 em "sair" ou com
// 3 em "falhar".
func claudeQueSai(t *testing.T) {
	t.Helper()
	bin := t.TempDir()
	script := "#!/bin/sh\necho pronto\nwhile read linha; do\n[ \"$linha\" = sair ] && exit 0\n[ \"$linha\" = falhar ] && exit 3\nsleep 0.2; echo \"fazendo $linha\"\ndone\n"
	if err := os.WriteFile(filepath.Join(bin, "claude"), []byte(script), 0o700); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	t.Setenv("CLAUDE_CONFIG_DIR", t.TempDir())
}

// digitar escreve uma linha no terminal do agente.
func digitar(t *testing.T, url string, agente, linha string) {
	t.Helper()
	ctx, cancelar := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancelar()
	conn, _, err := websocket.Dial(ctx, "ws"+strings.TrimPrefix(url, "http")+"/v1/agentes/"+agente+"/terminal", nil)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.CloseNow()
	conn.Write(ctx, websocket.MessageBinary, []byte(linha+"\r"))
}

func terminou(agente float64) func(map[string]any) bool {
	return func(m map[string]any) bool { return m["tipo"] == "agente.terminou" && m["agente_id"] == agente }
}

func TestTarefaVaiParaRevisaoEConcluidoSozinha(t *testing.T) {
	claudeQueSai(t)
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "loja-web", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Nova tela de pedidos"})
	eventos := ouvir(t, srv.URL, "1")

	// Dois agentes de IA e um terminal comum, que não conta.
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "testador"})
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "shell", "papel": "dev"})
	eventos.esperar("tarefa aguardando", coluna("tarefa.atualizada", "aguardando", "automatico"))

	// Um termina, o outro ainda roda: a tarefa fica.
	digitar(t, srv.URL, "1", "sair")
	eventos.esperar("fim do primeiro", terminou(1))
	if _, lista := pedirLista(t, srv.URL+"/v1/projetos/1/tarefas"); lista[0]["coluna"] != "aguardando" {
		t.Errorf("andou com um agente ainda rodando: %v", lista[0]["coluna"])
	}
	// O segundo termina bem: todos terminaram, vai para Revisão.
	digitar(t, srv.URL, "2", "sair")
	eventos.esperar("tarefa em revisão", coluna("tarefa.atualizada", "revisao", "automatico"))

	// O revisor entra e termina bem: Concluído.
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "revisor"})
	eventos.esperar("revisor iniciou", func(m map[string]any) bool { return m["tipo"] == "agente.iniciou" && m["agente_id"] == 4.0 })
	digitar(t, srv.URL, "4", "sair")
	eventos.esperar("tarefa concluída", coluna("tarefa.atualizada", "concluido", "automatico"))
}

func TestTarefaNaoAndaComErroNemComMudancaSua(t *testing.T) {
	claudeQueSai(t)
	srv := servidorComDados(t)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "loja-web", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Com erro"})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "No backlog"})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Revisão sem revisor"})
	eventos := ouvir(t, srv.URL, "1")

	// Um agente que sai com erro não leva a tarefa para Revisão.
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	eventos.esperar("tarefa 1 aguardando", coluna("tarefa.atualizada", "aguardando", "automatico"))
	digitar(t, srv.URL, "1", "falhar")
	eventos.esperar("fim com erro", terminou(1))

	// Você pôs a tarefa de volta no Backlog: o fim do agente não a tira de lá.
	pedir(t, "POST", srv.URL+"/v1/tarefas/2/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	eventos.esperar("agente 2 iniciou", func(m map[string]any) bool { return m["tipo"] == "agente.iniciou" && m["agente_id"] == 2.0 })
	pedir(t, "PATCH", srv.URL+"/v1/tarefas/2", map[string]string{"coluna": "backlog"})
	digitar(t, srv.URL, "2", "sair")
	eventos.esperar("fim do agente 2", terminou(2))

	// Em Revisão, um agente que não é revisor terminando não conclui.
	pedir(t, "PATCH", srv.URL+"/v1/tarefas/3", map[string]string{"coluna": "revisao"})
	pedir(t, "POST", srv.URL+"/v1/tarefas/3/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	eventos.esperar("agente 3 iniciou", func(m map[string]any) bool { return m["tipo"] == "agente.iniciou" && m["agente_id"] == 3.0 })
	digitar(t, srv.URL, "3", "sair")
	eventos.esperar("fim do agente 3", terminou(3))

	// As regras rodam logo depois de o fim ser gravado: um instante basta.
	time.Sleep(300 * time.Millisecond)
	_, lista := pedirLista(t, srv.URL+"/v1/projetos/1/tarefas")
	colunas := map[any]any{}
	for _, tarefa := range lista {
		colunas[tarefa["titulo"]] = tarefa["coluna"]
	}
	if colunas["Com erro"] != "aguardando" || colunas["No backlog"] != "backlog" || colunas["Revisão sem revisor"] != "revisao" {
		t.Errorf("colunas: %v", colunas)
	}
}

// Um agente que fica quieto antes de a tarefa sair do Backlog ainda a leva para
// Aguardando: ele não muda mais de estado, e ninguém voltaria a olhar.
func TestTarefaAguardaQuandoOAgenteSeCalaLogoAoAbrir(t *testing.T) {
	bin := t.TempDir()
	if err := os.WriteFile(filepath.Join(bin, "claude"), []byte("#!/bin/sh\nread linha\n"), 0o700); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	t.Setenv("CLAUDE_CONFIG_DIR", t.TempDir())
	tempos := temposDeTeste
	temposDeTeste.Silencio = time.Microsecond
	srv := servidorComDados(t)
	temposDeTeste = tempos
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "loja-web", "caminho": t.TempDir()})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Quieta"})
	eventos := ouvir(t, srv.URL, "1")
	pedir(t, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	eventos.esperar("tarefa aguardando", coluna("tarefa.atualizada", "aguardando", "automatico"))
}

func TestAbasDaTarefaLinhaDescricaoEArquivos(t *testing.T) {
	srv := servidorComDados(t)
	pasta := t.TempDir()
	os.WriteFile(filepath.Join(pasta, "pedidos.go"), []byte("package main // pedido\n"), 0o600)
	pedir(t, "POST", srv.URL+"/v1/perfis", map[string]string{"nome": "Profissional"})
	pedir(t, "POST", srv.URL+"/v1/perfis/1/workspaces", map[string]string{"nome": "W"})
	pedir(t, "POST", srv.URL+"/v1/workspaces/1/projetos", map[string]string{"nome": "loja-web", "caminho": pasta})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Tela de pedidos"})
	pedir(t, "POST", srv.URL+"/v1/projetos/1/tarefas", map[string]string{"titulo": "Outra"})

	// A linha do tempo de uma tarefa só traz os eventos dela.
	status, linha := pedir(t, "GET", srv.URL+"/v1/perfis/1/linha-do-tempo?tarefa=2", nil)
	dias, _ := linha["dias"].([]any)
	if status != http.StatusOK || len(dias) != 1 {
		t.Fatalf("linha da tarefa: %d %v", status, linha)
	}
	for _, item := range dias[0].(map[string]any)["itens"].([]any) {
		if item.(map[string]any)["tarefa_id"] != 2.0 {
			t.Errorf("item de outra tarefa: %v", item)
		}
	}
	if status, _ := pedir(t, "GET", srv.URL+"/v1/perfis/1/linha-do-tempo?tarefa=99", nil); status != http.StatusNotFound {
		t.Errorf("tarefa de fora: %d", status)
	}
	if status, _ := pedir(t, "GET", srv.URL+"/v1/perfis/1/linha-do-tempo?tarefa=1&projeto=1", nil); status != http.StatusBadRequest {
		t.Errorf("tarefa com projeto: %d", status)
	}

	// Descrição: vazia até alguém escrever; depois, o texto e o autor.
	if status, d := pedir(t, "GET", srv.URL+"/v1/tarefas/1/descricao", nil); status != http.StatusOK || d["texto"] != "" || d["autor"] != "" {
		t.Errorf("descrição vazia: %d %v", status, d)
	}
	pedir(t, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": "2026-10-02", "texto": "Tela pronta"})
	if status, d := pedir(t, "GET", srv.URL+"/v1/tarefas/1/descricao", nil); status != http.StatusOK || d["texto"] != "Tela pronta" || d["autor"] != "Você" {
		t.Errorf("descrição: %d %v", status, d)
	}

	// Arquivos: a busca por nome funciona sem git; texto e mudanças pedem git.
	if status, r := pedir(t, "GET", srv.URL+"/v1/tarefas/1/arquivos/busca?termo=ped", nil); status != http.StatusOK || len(r["arquivos"].([]any)) != 1 {
		t.Errorf("busca por nome: %d %v", status, r)
	}
	for _, rota := range []string{"/v1/tarefas/1/arquivos/texto?termo=pedido", "/v1/tarefas/1/mudancas", "/v1/tarefas/1/mudancas/arquivo?caminho=pedidos.go"} {
		if status, r := pedir(t, "GET", srv.URL+rota, nil); status != http.StatusBadRequest || r["erro"] != "a pasta da tarefa não é um repositório git" {
			t.Errorf("%s sem git: %d %v", rota, status, r)
		}
	}
	if status, _ := pedir(t, "GET", srv.URL+"/v1/tarefas/1/mudancas/arquivo?caminho=../fora", nil); status != http.StatusBadRequest {
		t.Errorf("caminho de fora: %d", status)
	}
}

// Retomar a conversa numa tarefa concluída reabre a tarefa: ela volta para
// Trabalhando (senão ficaria escondida nas concluídas de outro dia). A
// tarefa é concluída por fora (automática), como a de outro dia: concluir
// por você remove os agentes dela em segundo plano.
func TestAgenteNumaTarefaConcluidaReabreATarefa(t *testing.T) {
	claudeFalso(t)
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	concluido := "concluido"
	if _, err := servidor.Banco.AtualizarTarefa(context.Background(), 1, dados.Mudanca{Coluna: &concluido}, dados.OrigemAutomatica); err != nil {
		t.Fatal(err)
	}
	if status, agente := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"}); status != http.StatusOK {
		t.Fatalf("criar agente: %d %v", status, agente)
	}
	esperarAte(t, "a tarefa reaberta", func() bool {
		t1, _, _, err := servidor.Banco.Tarefa(context.Background(), 1)
		return err == nil && t1.Coluna == "trabalhando" && t1.ConcluidaEm == ""
	})
}

// Parar um agente encerra o programa, mas o agente continua na tarefa
// (parado) e "iniciar" liga de novo.
func TestPararAgenteGuardaOAgente(t *testing.T) {
	claudeFalso(t)
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	status, criado := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	if status != http.StatusOK {
		t.Fatalf("criar agente: %d %v", status, criado)
	}
	id := int64(criado["id"].(float64))
	url := srv.URL + "/v1/agentes/" + strconv.FormatInt(id, 10)
	if status, r := pedirComo(t, tokenTela, "POST", url+"/parar", nil); status != http.StatusOK {
		t.Fatalf("parar: %d %v", status, r)
	}
	esperarAte(t, "o agente parado", func() bool { return !servidor.Agentes.Ativa(id) })
	if _, err := servidor.Banco.Agente(context.Background(), id); err != nil {
		t.Fatalf("o agente sumiu ao parar: %v", err)
	}
	if status, r := pedirComo(t, tokenTela, "POST", url+"/iniciar", nil); status != http.StatusOK {
		t.Fatalf("iniciar de novo: %d %v", status, r)
	}
	esperarAte(t, "o agente ligado de novo", func() bool { return servidor.Agentes.Ativa(id) })
}

// A conversa do agente vem do arquivo que o Claude Code guarda.
func TestConversaDoAgenteLeOArquivoDaSessao(t *testing.T) {
	claudeFalso(t)
	config := t.TempDir()
	t.Setenv("CLAUDE_CONFIG_DIR", config)
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	status, criado := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	if status != http.StatusOK {
		t.Fatalf("criar agente: %d %v", status, criado)
	}
	id := int64(criado["id"].(float64))
	url := srv.URL + "/v1/agentes/" + strconv.FormatInt(id, 10) + "/conversa"
	if _, r := pedirComo(t, tokenTela, "GET", url, nil); r["sessao"] != false {
		t.Fatalf("sem arquivo: %v", r)
	}
	agente, _ := servidor.Banco.Agente(context.Background(), id)
	tarefa, projeto, _, _ := servidor.Banco.Tarefa(context.Background(), 1)
	caminho := sessoes.Caminho(config, tarefa.Pasta(projeto), agente.Sessao)
	os.MkdirAll(filepath.Dir(caminho), 0o700)
	os.WriteFile(caminho, []byte(`{"type":"user","message":{"content":"oi"}}`+"\n"+`{"type":"assistant","message":{"content":[{"type":"text","text":"Olá!"}]}}`+"\n"), 0o600)
	_, r := pedirComo(t, tokenTela, "GET", url, nil)
	lista, _ := r["mensagens"].([]any)
	if r["sessao"] != true || len(lista) != 2 || lista[1].(map[string]any)["texto"] != "Olá!" {
		t.Fatalf("com arquivo: %v", r)
	}
	// O plano que o agente escreveu na conversa sai na rota dele.
	urlPlano := strings.TrimSuffix(url, "/conversa") + "/plano"
	if _, r := pedirComo(t, tokenTela, "GET", urlPlano, nil); r["tem"] != false {
		t.Fatalf("sem plano: %v", r)
	}
	plano := filepath.Join(t.TempDir(), "plan-for-review.md")
	os.WriteFile(plano, []byte("# Cupom"), 0o600)
	conversa, _ := os.ReadFile(caminho)
	os.WriteFile(caminho, append(conversa, `{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":{"file_path":"`+filepath.ToSlash(plano)+`","content":"x"}}]}}`+"\n"...), 0o600)
	if _, r := pedirComo(t, tokenTela, "GET", urlPlano, nil); r["tem"] != true || r["texto"] != "# Cupom" || r["quando"] == "" {
		t.Fatalf("com plano: %v", r)
	}
}
