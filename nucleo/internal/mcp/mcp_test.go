package mcp

import (
	"bufio"
	"context"
	"encoding/json"
	"io"
	"strings"
	"sync"
	"testing"
	"time"
	"unicode/utf8"
)

// nucleoFalso guarda os pedidos e responde como o núcleo.
type nucleoFalso struct {
	mu      sync.Mutex
	pedidos []string
	corpos  []any
}

func (n *nucleoFalso) Pedir(ctx context.Context, metodo, caminho string, corpo any) (int, []byte, error) {
	n.mu.Lock()
	n.pedidos = append(n.pedidos, metodo+" "+caminho)
	n.corpos = append(n.corpos, corpo)
	n.mu.Unlock()
	switch {
	case caminho == "/v1/agente/tarefa":
		return 200, []byte(`{"titulo":"Nova tela de pedidos","pedidos":[]}`), nil
	case caminho == "/v1/agente/nota" && metodo == "PUT":
		return 200, []byte(`{"tipo":"daily","periodo":"2026-10-02","texto":"x"}`), nil
	case strings.HasPrefix(caminho, "/v1/agente/navegador/captura"):
		return 200, []byte(`{"png":"iVBORw0KGgo=","anexo":9}`), nil
	case caminho == "/v1/agente/navegador":
		return 400, []byte(`{"erro":"Só endereços http, https ou arquivos desta pasta"}`), nil
	case caminho == "/v1/agente/lousa":
		return 200, []byte(`{"lousa":3,"elementos":[{"id":1,"tipo":"nota","texto":"Fluxo da tela"}]}`), nil
	case caminho == "/v1/agente/lousa/elementos" && metodo == "DELETE":
		return 200, []byte(`{"lousa":3,"removidos":[7,9]}`), nil
	case caminho == "/v1/agente/lousa/elementos":
		return 200, []byte(`{"lousa":3,"ids":[7,8,9],"refs":{"a":7,"b":8}}`), nil
	case caminho == "/v1/agente/coluna":
		return 200, []byte(`{"tarefa":1,"coluna":"concluido"}`), nil
	case caminho == "/v1/agente/subagentes?agente=3":
		return 200, []byte(`{"agora":100000,"subagentes":[{"id":"a1","tipo":"general-purpose","descricao":"Testando o carrossel","estado":"rodando","inicio":46780,"ultima":96400,"ferramentas":4,"passo":{"tipo":"ferramenta","nome":"Bash","argumento":"npm test"}},{"id":"a2","tipo":"Explore","descricao":"Achar o cupom","estado":"terminou","inicio":1000,"ultima":1130,"ferramentas":9}]}`), nil
	case caminho == "/v1/agente/subagentes":
		return 200, []byte(`{"agora":100000,"subagentes":[]}`), nil
	case caminho == "/v1/agente/subagentes/a1?max=20":
		return 200, []byte(`{"mensagens":[{"tipo":"voce","texto":"Teste o carrossel","hora":"09:10"},{"tipo":"ferramenta","nome":"Bash","argumento":"npm test","hora":"09:11"},{"tipo":"agente","texto":"Passou.","hora":"09:12"}]}`), nil
	case caminho == "/v1/agente/plano" && metodo == "GET":
		return 200, []byte(`{"texto":"# Cupom\n1. limitar","cortado":false}`), nil
	case caminho == "/v1/agente/plano":
		return 200, []byte(`{"gravado":true}`), nil
	case caminho == "/v1/agente/comandos" && metodo == "GET":
		return 200, []byte(`{"projeto":"loja-web","workspace":"loja","comandos":[{"id":2,"projeto":"loja-api","nome":"api","comando":"go run .","pasta":"","variaveis":["PORTA"],"proposta":true,"rodando":false}]}`), nil
	case caminho == "/v1/agente/comandos":
		return 200, []byte(`{"id":5,"projeto":"loja-web","nome":"app","proposta":true}`), nil
	case caminho == "/v1/agente/bancos":
		return 200, []byte(`{"conexoes":[{"id":4,"nome":"loja-web-dev","tipo":"postgres","banco":"loja"}]}`), nil
	case caminho == "/v1/agente/bancos/4/consultas":
		return 200, []byte(`{"texto":"1 linhas · 3 ms\nid | total\n1 | 10.50\n","linhas":1}`), nil
	case caminho == "/v1/agente/bancos/5/consultas":
		// Espera a aprovação até a chamada ser cancelada.
		<-ctx.Done()
		return 0, nil, ctx.Err()
	}
	return 404, []byte(`{"erro":"não encontrado"}`), nil
}

type clienteMCP struct {
	t     *testing.T
	envia io.WriteCloser
	le    *bufio.Scanner
	fim   chan error
}

func conectar(t *testing.T, n Cliente) *clienteMCP {
	t.Helper()
	entradaLe, entradaEscreve := io.Pipe()
	saidaLe, saidaEscreve := io.Pipe()
	s := &Servidor{Nucleo: n, Versao: "teste"}
	c := &clienteMCP{t: t, envia: entradaEscreve, le: bufio.NewScanner(saidaLe), fim: make(chan error, 1)}
	c.le.Buffer(nil, 4<<20)
	go func() {
		c.fim <- s.Servir(context.Background(), entradaLe, saidaEscreve)
		saidaEscreve.Close()
	}()
	t.Cleanup(func() { entradaEscreve.Close() })
	return c
}

func (c *clienteMCP) mandar(linha string) {
	c.t.Helper()
	if _, err := io.WriteString(c.envia, linha+"\n"); err != nil {
		c.t.Fatal(err)
	}
}

func (c *clienteMCP) receber() map[string]any {
	c.t.Helper()
	if !c.le.Scan() {
		c.t.Fatalf("sem resposta: %v", c.le.Err())
	}
	var m map[string]any
	if err := json.Unmarshal(c.le.Bytes(), &m); err != nil {
		c.t.Fatalf("resposta inválida %q: %v", c.le.Text(), err)
	}
	return m
}

func (c *clienteMCP) chamar(id int, ferramenta, argumentos string) map[string]any {
	c.t.Helper()
	c.mandar(`{"jsonrpc":"2.0","id":` + itoa(id) + `,"method":"tools/call","params":{"name":"` + ferramenta + `","arguments":` + argumentos + `,"_meta":{"progressToken":1}}}`)
	return c.receber()
}

func itoa(n int) string { b, _ := json.Marshal(n); return string(b) }

func resultado(t *testing.T, m map[string]any) (string, bool) {
	t.Helper()
	r, ok := m["result"].(map[string]any)
	if !ok {
		t.Fatalf("sem resultado: %v", m)
	}
	conteudo, _ := r["content"].([]any)
	var textos []string
	for _, c := range conteudo {
		if c, _ := c.(map[string]any); c["type"] == "text" {
			textos = append(textos, c["text"].(string))
		}
	}
	erro, _ := r["isError"].(bool)
	return strings.Join(textos, "\n"), erro
}

func TestServidorMCP(t *testing.T) {
	nucleo := &nucleoFalso{}
	c := conectar(t, nucleo)

	c.mandar(`{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"falso","version":"1"}}}`)
	ini := c.receber()["result"].(map[string]any)
	if ini["protocolVersion"] != "2025-03-26" || ini["serverInfo"].(map[string]any)["name"] != "colmeia" {
		t.Errorf("initialize: %v", ini)
	}
	c.mandar(`{"jsonrpc":"2.0","method":"notifications/initialized"}`)
	// Versão desconhecida: responde com a mais nova.
	c.mandar(`{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}`)
	if v := c.receber()["result"].(map[string]any)["protocolVersion"]; v != Versoes[0] {
		t.Errorf("versão desconhecida: %v", v)
	}

	c.mandar(`{"jsonrpc":"2.0","id":3,"method":"tools/list"}`)
	ferramentas := c.receber()["result"].(map[string]any)["tools"].([]any)
	var nomes []string
	for _, f := range ferramentas {
		nomes = append(nomes, f.(map[string]any)["name"].(string))
	}
	if strings.Join(nomes, ",") != "ler_tarefa,ler_nota,complementar_nota,escrever_nota,mover_tarefa,criar_tarefa,listar_projetos,transferir_tarefa,listar_tarefas,anexar_imagem,publicar_pagina,mostrar_plano,ler_plano,atualizar_plano,listar_subagentes,ler_subagente,abrir_navegador,capturar_navegador,concluir_pedido,ler_lousa,acrescentar_a_lousa,apagar_da_lousa,ler_quadro_da_reuniao,montar_quadro_da_reuniao,escrever_quadro_da_reuniao,ler_conhecimento,anotar_conhecimento,listar_plays,propor_play,listar_bancos,consultar_banco" {
		t.Errorf("ferramentas: %v", nomes)
	}

	if texto, erro := resultado(t, c.chamar(4, "ler_tarefa", `{}`)); erro || !strings.Contains(texto, "Nova tela de pedidos") {
		t.Errorf("ler_tarefa: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(5, "complementar_nota", `{"texto":"Total de testes: 42","pedido":7}`)); erro || !strings.Contains(texto, "daily") {
		t.Errorf("complementar_nota: %q %v", texto, erro)
	}
	// Argumento desconhecido: erro da ferramenta, sem chegar ao núcleo.
	antes := len(nucleo.pedidos)
	if texto, erro := resultado(t, c.chamar(6, "complementar_nota", `{"texto":"x","tarefa":3}`)); !erro || !strings.Contains(texto, "argumentos inválidos") {
		t.Errorf("argumento desconhecido: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(7, "complementar_nota", `{"texto":5}`)); !erro {
		t.Errorf("argumento com tipo errado: %q", texto)
	}
	if len(nucleo.pedidos) != antes {
		t.Errorf("argumentos inválidos chegaram ao núcleo: %v", nucleo.pedidos)
	}
	// Erro do núcleo volta como isError, com a mensagem dele.
	if texto, erro := resultado(t, c.chamar(8, "abrir_navegador", `{"url":"javascript:alert(1)"}`)); !erro || !strings.Contains(texto, "Só endereços") {
		t.Errorf("url recusada: %q %v", texto, erro)
	}
	m := c.chamar(9, "capturar_navegador", `{}`)
	conteudo := m["result"].(map[string]any)["content"].([]any)
	if imagem := conteudo[0].(map[string]any); imagem["type"] != "image" || imagem["mimeType"] != "image/png" || imagem["data"] == "" {
		t.Errorf("captura: %v", conteudo)
	}
	if corpo := nucleo.corpos[len(nucleo.corpos)-1].(map[string]any); corpo["anexar"] != true {
		t.Errorf("captura anexa por padrão: %v", corpo)
	}

	// O plano: mostrar, ler e corrigir um trecho.
	if texto, erro := resultado(t, c.chamar(20, "mostrar_plano", `{"texto":"# Cupom"}`)); erro || !strings.Contains(texto, "na tela") {
		t.Errorf("mostrar_plano: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(21, "mostrar_plano", `{}`)); !erro {
		t.Errorf("mostrar_plano sem plano: %q", texto)
	}
	if texto, erro := resultado(t, c.chamar(22, "ler_plano", `{}`)); erro || texto != "# Cupom\n1. limitar" {
		t.Errorf("ler_plano: %q %v", texto, erro)
	}
	// Os subagentes: a lista em frases e a conversa de um.
	if texto, erro := resultado(t, c.chamar(24, "listar_subagentes", `{"agente":3}`)); erro ||
		!strings.Contains(texto, "a1 · Testando o carrossel (general-purpose) · rodando há 14h47 · sem novidade há 1h00 · 4 ferramentas · último passo: Bash npm test") ||
		!strings.Contains(texto, "a2 · Achar o cupom (Explore) · terminou, levou 2 min") {
		t.Errorf("listar_subagentes: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(25, "listar_subagentes", `{}`)); erro || !strings.Contains(texto, "Nenhum subagente") {
		t.Errorf("sem subagentes: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(26, "ler_subagente", `{"id":"a1"}`)); erro || texto != "[09:10] pedido: Teste o carrossel\n[09:11] ferramenta: Bash npm test\n[09:12] subagente: Passou." {
		t.Errorf("ler_subagente: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(23, "atualizar_plano", `{"de":"limitar","para":"limitar ao subtotal"}`)); erro || nucleo.pedidos[len(nucleo.pedidos)-1] != "PATCH /v1/agente/plano" {
		t.Errorf("atualizar_plano: %q %v", texto, erro)
	}

	// Mover a tarefa: qualquer coluna do quadro, a sua ou outra do projeto.
	if texto, erro := resultado(t, c.chamar(15, "mover_tarefa", `{"coluna":"concluido"}`)); erro || !strings.Contains(texto, "Concluído") {
		t.Errorf("mover_tarefa: %q %v", texto, erro)
	}
	if p := nucleo.pedidos[len(nucleo.pedidos)-1]; p != "POST /v1/agente/coluna" {
		t.Errorf("pedido de mover: %s", p)
	}
	antes = len(nucleo.pedidos)
	for _, ruim := range []string{`{}`, `{"coluna":"feito"}`, `{"coluna":5}`} {
		if texto, erro := resultado(t, c.chamar(16, "mover_tarefa", ruim)); !erro {
			t.Errorf("mover_tarefa aceitou %s: %q", ruim, texto)
		}
	}
	if len(nucleo.pedidos) != antes {
		t.Errorf("argumentos ruins chegaram ao núcleo: %v", nucleo.pedidos[antes:])
	}
	for _, f := range ferramentas {
		if f := f.(map[string]any); f["name"] == "mover_tarefa" && !strings.Contains(f["description"].(string), "SOMENTE quando o usuário pedir") {
			t.Errorf("a descrição precisa dizer que é só a pedido: %v", f["description"])
		}
	}

	// O Play: listar o do workspace e propor um (o usuário aceita na tela).
	if texto, erro := resultado(t, c.chamar(30, "listar_plays", `{}`)); erro || !strings.Contains(texto, "[2] loja-api › api: go run . · proposta") || !strings.Contains(texto, "variáveis: [PORTA]") {
		t.Errorf("listar_plays: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(31, "propor_play", `{"nome":"app","comando":"flutter run -d linux","pasta":"app","ambiente":[{"nome":"PORTA","valor":"8081"}]}`)); erro || !strings.Contains(texto, "Proposto o Play “app” no projeto loja-web") {
		t.Errorf("propor_play: %q %v", texto, erro)
	}
	if p := nucleo.pedidos[len(nucleo.pedidos)-1]; p != "POST /v1/agente/comandos" {
		t.Errorf("pedido de propor: %s", p)
	}
	corpo, _ := json.Marshal(nucleo.corpos[len(nucleo.corpos)-1])
	if !strings.Contains(string(corpo), `"ambiente":[{"nome":"PORTA","valor":"8081"}]`) || !strings.Contains(string(corpo), `"pasta":"app"`) {
		t.Errorf("corpo do propor: %s", corpo)
	}
	antes = len(nucleo.pedidos)
	for _, ruim := range []string{`{}`, `{"nome":"x"}`, `{"nome":" ","comando":"ls"}`, `{"nome":"x","comando":"ls","tarefa":2}`} {
		if texto, erro := resultado(t, c.chamar(32, "propor_play", ruim)); !erro {
			t.Errorf("propor_play aceitou %s: %q", ruim, texto)
		}
	}
	if len(nucleo.pedidos) != antes {
		t.Errorf("argumentos ruins chegaram ao núcleo: %v", nucleo.pedidos[antes:])
	}

	// A lousa da tarefa: ler e acrescentar (com refs e ligações).
	if texto, erro := resultado(t, c.chamar(20, "ler_lousa", `{}`)); erro || !strings.Contains(texto, "Fluxo da tela") {
		t.Errorf("ler_lousa: %q %v", texto, erro)
	}
	itens := `{"itens":[{"ref":"a","tipo":"nota","texto":"# Tela"},{"ref":"b","tipo":"codigo","texto":"tela -> api"},{"tipo":"ligacao","de":"a","para":"b","texto":"chama"}]}`
	if texto, erro := resultado(t, c.chamar(21, "acrescentar_a_lousa", itens)); erro || !strings.Contains(texto, "Acrescentei 3 itens") {
		t.Errorf("acrescentar_a_lousa: %q %v", texto, erro)
	}
	corpo, _ = json.Marshal(nucleo.corpos[len(nucleo.corpos)-1])
	if !strings.Contains(string(corpo), `"de":"a"`) || !strings.Contains(string(corpo), `"elementos":[`) {
		t.Errorf("corpo levado ao núcleo: %s", corpo)
	}
	antes = len(nucleo.pedidos)
	for _, ruim := range []string{`{"itens":[]}`, `{"itens":[{"tipo":"nota","mover":true}]}`, `{"itens":[{"tipo":"nota"}],"tarefa":2}`} {
		if texto, erro := resultado(t, c.chamar(22, "acrescentar_a_lousa", ruim)); !erro {
			t.Errorf("argumentos ruins aceitos (%s): %q", ruim, texto)
		}
	}
	if len(nucleo.pedidos) != antes {
		t.Errorf("argumentos ruins da lousa chegaram ao núcleo")
	}
	// Apagar: pelos ids ou tudo; sem os dois, nem chega ao núcleo.
	if texto, erro := resultado(t, c.chamar(23, "apagar_da_lousa", `{"ids":[7]}`)); erro || !strings.Contains(texto, "Apaguei 2 itens") {
		t.Errorf("apagar_da_lousa: %q %v", texto, erro)
	}
	if ultimo := nucleo.pedidos[len(nucleo.pedidos)-1]; ultimo != "DELETE /v1/agente/lousa/elementos" {
		t.Errorf("pedido de apagar: %q", ultimo)
	}
	antes = len(nucleo.pedidos)
	if _, erro := resultado(t, c.chamar(24, "apagar_da_lousa", `{}`)); !erro || len(nucleo.pedidos) != antes {
		t.Error("apagar sem ids nem tudo foi aceito")
	}
	for _, f := range ferramentas {
		if f := f.(map[string]any); f["name"] == "acrescentar_a_lousa" {
			props := f["inputSchema"].(map[string]any)["properties"].(map[string]any)
			item := props["itens"].(map[string]any)["items"].(map[string]any)
			if item["additionalProperties"] != false || item["properties"].(map[string]any)["tipo"] == nil {
				t.Errorf("esquema do item da lousa: %v", item)
			}
		}
	}

	// Ferramenta inexistente e método desconhecido: erros do protocolo.
	if e := c.chamar(10, "apagar_tudo", `{}`)["error"].(map[string]any); e["code"] != float64(erroParametros) {
		t.Errorf("ferramenta inexistente: %v", e)
	}
	c.mandar(`{"jsonrpc":"2.0","id":11,"method":"resources/list"}`)
	if e := c.receber()["error"].(map[string]any); e["code"] != float64(erroMetodo) {
		t.Errorf("método desconhecido: %v", e)
	}
	c.mandar(`{"jsonrpc":"2.0","id":12,"method":"ping"}`)
	if r := c.receber(); r["result"] == nil {
		t.Errorf("ping: %v", r)
	}
	c.mandar(`isto não é json`)
	if e := c.receber()["error"].(map[string]any); e["code"] != float64(erroLeitura) {
		t.Errorf("json inválido: %v", e)
	}
	// Uma linha grande demais é descartada inteira e o servidor continua.
	c.mandar(`{"jsonrpc":"2.0","id":13,"method":"ping","params":{"x":"` + strings.Repeat("a", MaxLinha) + `"}}`)
	if e := c.receber()["error"].(map[string]any); e["code"] != float64(erroPedido) {
		t.Errorf("linha grande: %v", e)
	}
	c.mandar(`{"jsonrpc":"2.0","id":14,"method":"ping"}`)
	if r := c.receber(); r["id"] != 14.0 {
		t.Errorf("depois da linha grande: %v", r)
	}
	c.envia.Close()
	if err := <-c.fim; err != nil {
		t.Errorf("fim: %v", err)
	}
}

func TestConsultarBancoECancelar(t *testing.T) {
	nucleo := &nucleoFalso{}
	c := conectar(t, nucleo)
	if texto, erro := resultado(t, c.chamar(1, "listar_bancos", `{}`)); erro || !strings.Contains(texto, "loja-web-dev") {
		t.Errorf("listar_bancos: %q %v", texto, erro)
	}
	if texto, erro := resultado(t, c.chamar(2, "consultar_banco", `{"conexao":4,"sql":"SELECT id, total FROM pedidos"}`)); erro || !strings.Contains(texto, "1 | 10.50") {
		t.Errorf("consultar_banco: %q %v", texto, erro)
	}
	if _, erro := resultado(t, c.chamar(3, "consultar_banco", `{"conexao":4}`)); !erro {
		t.Error("sem SQL")
	}
	// Uma consulta esperando aprovação não segura as outras chamadas, e o
	// cancelamento do cliente chega ao núcleo.
	c.mandar(`{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"consultar_banco","arguments":{"conexao":5,"sql":"SELECT 1"}}}`)
	c.mandar(`{"jsonrpc":"2.0","id":5,"method":"ping"}`)
	if r := c.receber(); r["id"] != 5.0 {
		t.Fatalf("o ping esperou a consulta: %v", r)
	}
	c.mandar(`{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":4,"reason":"Esc"}}`)
	r := c.receber()
	if r["id"] != 4.0 {
		t.Fatalf("resposta da cancelada: %v", r)
	}
	if _, erro := resultado(t, r); !erro {
		t.Error("cancelada volta como erro")
	}
	for _, f := range Ferramentas {
		if f.Nome == "consultar_banco" && f.prazo < 5*time.Minute {
			t.Errorf("o prazo da consulta precisa cobrir a aprovação: %v", f.prazo)
		}
	}
	c.envia.Close()
	<-c.fim
}

// O Claude Code corta em 4.096 letras as instruções e a descrição de cada
// ferramenta: o fim some sem aviso, e o agente não fica sabendo.
func TestInstrucoesCabemNoClaudeCode(t *testing.T) {
	if n := utf8.RuneCountInString(instrucoesGerais); n > 4096 {
		t.Errorf("instruções com %d letras", n)
	}
	for _, f := range Ferramentas {
		if n := utf8.RuneCountInString(f.Descricao); n > 4096 {
			t.Errorf("%s: descrição com %d letras", f.Nome, n)
		}
	}
	if !strings.Contains(instrucoesGerais, "mostrar_plano") {
		t.Error("as instruções não falam do plano")
	}
}
