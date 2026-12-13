//go:build unix

package api

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/formato"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/montagem"
)

func TestMontagemSegueATarefaEDesenhaALousaDaReuniao(t *testing.T) {
	esperaSimples, esperaMontador, esperaNota := EsperaSimples, EsperaMontador, EsperaNota
	EsperaSimples, EsperaMontador, EsperaNota = 10*time.Millisecond, time.Hour, time.Hour
	t.Cleanup(func() { EsperaSimples, EsperaMontador, EsperaNota = esperaSimples, esperaMontador, esperaNota })
	claudeQueAnota(t)
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)

	// A tarefa entra em andamento com a nota do dia: a montagem simples sai da nota.
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "trabalhando"})
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": formato.ExemploNotaDaily})
	var m map[string]any
	esperarAte(t, "a montagem da nota", func() bool {
		_, m = pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil)
		cartoes, _ := m["cartoes"].([]any)
		return m["origem"] == "simples" && len(cartoes) == 5
	})
	if m["topico"] != "Nova tela de pedidos" || !strings.HasPrefix(fmt.Sprint(m["frase"]), "O frete do checkout") {
		t.Fatalf("montagem: %v", m)
	}
	cartoes := m["cartoes"].([]any)
	titulos := []string{"O que mudou", "Sintoma e causa", "Como funciona", "Como testei", "Falta"}
	for i, titulo := range titulos {
		if cartoes[i].(map[string]any)["titulo"] != titulo {
			t.Errorf("cartão %d: %v", i, cartoes[i])
		}
	}
	// O deck leva a montagem de cada tarefa.
	_, deck := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/perfis/1/apresentacao?tipo=daily", nil)
	slides, _ := deck["slides"].([]any)
	if len(slides) != 1 || slides[0].(map[string]any)["montagem"].(map[string]any)["topico"] != "Nova tela de pedidos" {
		t.Fatalf("deck: %v", deck)
	}

	// A lousa da daily de hoje nasce desenhada: o cartão da tarefa, os
	// cartões em coluna e as setas, tudo do montador e marcado com a tarefa.
	status, lousa := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/perfis/1/daily/lousa", nil)
	if status != http.StatusOK || lousa["lousa"].(map[string]any)["dono"].(map[string]any)["dia"] != hoje() {
		t.Fatalf("lousa da daily: %d %v", status, lousa)
	}
	contar := func(elementos []any) (tarefas, notas, ligacoes, montador int, cartaoDaTarefa map[string]any) {
		for _, e := range elementos {
			el := e.(map[string]any)
			switch el["tipo"] {
			case "tarefa":
				tarefas++
				cartaoDaTarefa = el
			case "nota":
				notas++
			case "ligacao":
				ligacoes++
			}
			if el["autor"] == "montador" {
				montador++
			}
		}
		return
	}
	elementos := lousa["elementos"].([]any)
	tarefas, notas, ligacoes, montador, cartao := contar(elementos)
	if tarefas != 1 || notas != 5 || ligacoes != 5 || montador != len(elementos) || cartao["montagem_de"] != 1.0 || cartao["tarefa_ref"] != 1.0 {
		t.Fatalf("desenho: %d tarefas, %d notas, %d ligações, %d do montador: %v", tarefas, notas, ligacoes, montador, elementos)
	}
	lousaID := int64(lousa["lousa"].(map[string]any)["id"].(float64))

	// Mover um cartão o faz seu: remontar não mexe nele, e refaz o resto.
	// (A montagem agendada pela nota pode redesenhar a lousa logo depois
	// de aberta; daí a espera pelo cartão parado.)
	var r, movida map[string]any
	esperarAte(t, "mover o cartão", func() bool {
		_, lousa = pedirComo(t, tokenTela, "GET", fmt.Sprintf("%s/v1/lousas/%d", srv.URL, lousaID), nil)
		for _, e := range lousa["elementos"].([]any) {
			if el := e.(map[string]any); el["tipo"] == "nota" && el["titulo"] == "Falta" {
				movida = el
			}
		}
		status, r = pedirComo(t, tokenTela, "POST", fmt.Sprintf("%s/v1/lousas/%d/operacoes", srv.URL, lousaID), map[string]any{"operacoes": []map[string]any{
			{"op": "alterar", "id": movida["id"], "versao": movida["versao"], "campos": map[string]any{"x": 2000}},
		}})
		return status != http.StatusConflict
	})
	if status != http.StatusOK || r["elementos"].([]any)[0].(map[string]any)["autor"] != "voce" {
		t.Fatalf("mover o cartão: %d %v", status, r)
	}
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/montagem", nil)
	_, lousa = pedirComo(t, tokenTela, "GET", fmt.Sprintf("%s/v1/lousas/%d", srv.URL, lousaID), nil)
	elementos = lousa["elementos"].([]any)
	seu := 0
	for _, e := range elementos {
		if el := e.(map[string]any); el["autor"] == "voce" {
			seu++
			if el["id"] != movida["id"] || el["x"] != 2000.0 {
				t.Errorf("o seu cartão mudou: %v", el)
			}
		}
	}
	tarefas, notas, _, montador, _ = contar(elementos)
	if seu != 1 || tarefas != 1 || notas != 6 || montador != len(elementos)-1 {
		t.Errorf("depois de remontar: %d seus, %d tarefas, %d notas, %d do montador", seu, tarefas, notas, montador)
	}

	// Outra tarefa entra no dia: a lousa ganha a coluna dela, ligada à anterior.
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/tarefas/2", map[string]string{"coluna": "trabalhando"})
	esperarAte(t, "a segunda coluna", func() bool {
		_, lousa = pedirComo(t, tokenTela, "GET", fmt.Sprintf("%s/v1/lousas/%d", srv.URL, lousaID), nil)
		tarefas, _, _, _, _ = contar(lousa["elementos"].([]any))
		return tarefas == 2
	})
	// Na ordem do deck (a mais recente antes), lado a lado, e o último
	// cartão da primeira coluna liga ao cartão da tarefa seguinte.
	var primeira, segunda map[string]any
	for _, e := range lousa["elementos"].([]any) {
		if el := e.(map[string]any); el["tipo"] == "tarefa" {
			if primeira == nil || el["x"].(float64) < primeira["x"].(float64) {
				primeira, segunda = el, primeira
			} else {
				segunda = el
			}
		}
	}
	if segunda["x"].(float64) <= primeira["x"].(float64) || segunda["y"] != primeira["y"] {
		t.Errorf("colunas: %v %v", primeira, segunda)
	}
	var ultimo map[string]any
	for _, e := range lousa["elementos"].([]any) {
		if el := e.(map[string]any); el["tipo"] == "nota" && el["montagem_de"] == primeira["montagem_de"] && el["autor"] == "montador" && (ultimo == nil || el["y"].(float64) > ultimo["y"].(float64)) {
			ultimo = el
		}
	}
	ligada := false
	for _, e := range lousa["elementos"].([]any) {
		if el := e.(map[string]any); el["tipo"] == "ligacao" && el["de"] == ultimo["id"] && el["para"] == segunda["id"] {
			ligada = true
		}
	}
	if !ligada {
		t.Error("o último cartão da primeira coluna não liga à tarefa seguinte")
	}

	// A lousa da sprint atual também nasce desenhada, com as duas tarefas.
	_, sprints := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/perfis/1/sprints", nil)
	status, lousa = pedirComo(t, tokenTela, "POST", fmt.Sprintf("%s/v1/sprints/%v/lousa", srv.URL, sprints["atual"]), nil)
	tarefas, _, _, _, _ = contar(lousa["elementos"].([]any))
	if status != http.StatusOK || tarefas != 2 || lousa["lousa"].(map[string]any)["dono"].(map[string]any)["sprint_id"] != sprints["atual"] {
		t.Errorf("lousa da sprint: %d %d tarefas %v", status, tarefas, lousa["lousa"])
	}

	// O agente pede a montagem da tarefa dele; a tela, não por essa rota.
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	token := lerArquivo(servidor.DirCanal + "/agentes/1.token")
	if status, r := pedirComo(t, token, "POST", srv.URL+"/v1/agente/montagem", map[string]string{"reuniao": "daily"}); status != http.StatusOK || r["montando"] != true {
		t.Errorf("agente: %d %v", status, r)
	}
	if status, _ := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/agente/montagem", nil); status != http.StatusUnauthorized {
		t.Errorf("tela na rota do agente: %d", status)
	}

	// O montador com IA: ligado por padrão no perfil, desliga e liga pela
	// opção; com o Claude Code respondendo, a montagem vira dele.
	perfil := func() bool {
		p, err := servidor.Banco.Perfil(t.Context(), 1)
		if err != nil {
			t.Fatal(err)
		}
		return p.Montador
	}
	if !perfil() {
		t.Error("o montador nasce ligado")
	}
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/perfis/1", map[string]bool{"montador": false})
	if perfil() {
		t.Error("desligar não desligou")
	}
	claudeQueResponde(t, `{"topico":"Endereço da loja","frase":"O painel abre a gestão de cada loja pelo endereço certo.","cartoes":[{"titulo":"Endereço da loja","texto":"Campo novo no instalador e endpoint novo na central."},{"titulo":"Falta","texto":"Decidir com o time onde fica a gestão web."}]}`)
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/montagem", map[string]bool{"com_agente": true})
	time.Sleep(200 * time.Millisecond)
	if _, m = pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil); m["origem"] != "simples" {
		t.Errorf("desligado, o montador não roda: %v", m)
	}
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/perfis/1", map[string]bool{"montador": true})
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/montagem", map[string]bool{"com_agente": true})
	esperarAte(t, "a montagem com IA", func() bool {
		_, m = pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil)
		return m["origem"] == "montador"
	})
	if m["topico"] != "Endereço da loja" || len(m["cartoes"].([]any)) != 2 {
		t.Errorf("montagem com IA: %v", m)
	}
	// A lousa acompanha: a coluna da tarefa 1 agora tem dois cartões.
	esperarAte(t, "a lousa com a montagem nova", func() bool {
		_, lousa = pedirComo(t, tokenTela, "GET", fmt.Sprintf("%s/v1/lousas/%d", srv.URL, lousaID), nil)
		n := 0
		for _, e := range lousa["elementos"].([]any) {
			if el := e.(map[string]any); el["tipo"] == "nota" && el["montagem_de"] == 1.0 && el["autor"] == "montador" {
				n++
			}
		}
		return n == 2
	})
}

// A montagem feita por falta dentro de um pedido (a página abrindo) vai na
// resposta e não avisa a tela: cada aviso faria a tela pedir a página de
// novo, e cada pedido montaria outra vez o que ainda não estava gravado.
func TestMontagemFeitaPorFaltaNaoAvisaATela(t *testing.T) {
	esperaSimples, esperaMontador, esperaNota := EsperaSimples, EsperaMontador, EsperaNota
	EsperaSimples, EsperaMontador, EsperaNota = time.Hour, time.Hour, time.Hour
	t.Cleanup(func() { EsperaSimples, EsperaMontador, EsperaNota = esperaSimples, esperaMontador, esperaNota })
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "trabalhando"})
	tela, err := servidor.Avisos.Assinar(1)
	if err != nil {
		t.Fatal(err)
	}
	defer tela.Cancelar()

	_, deck := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/perfis/1/apresentacao?tipo=daily", nil)
	slides, _ := deck["slides"].([]any)
	if len(slides) != 1 || slides[0].(map[string]any)["montagem"].(map[string]any)["origem"] != "simples" {
		t.Fatalf("deck sem a montagem simples: %v", deck)
	}
	if _, m := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil); m["origem"] != "simples" {
		t.Fatalf("a montagem não ficou guardada: %v", m)
	}
	ctx, cancelar := context.WithTimeout(context.Background(), 300*time.Millisecond)
	defer cancelar()
	for {
		bruto, err := tela.Proxima(ctx)
		if err != nil {
			break
		}
		var aviso map[string]any
		_ = json.Unmarshal(bruto, &aviso)
		if aviso["tipo"] == "montagem.mudou" {
			t.Fatalf("a montagem por falta avisou a tela: %s", bruto)
		}
	}
}

// A montagem escrita na tela (origem "sua") fica: a montagem simples que a
// mudança da tarefa refaria e o montador passam por ela; só o remontar,
// pedido pela tela, a troca.
func TestMontagemSuaSoSaiNoRemontar(t *testing.T) {
	esperaSimples, esperaMontador, esperaNota := EsperaSimples, EsperaMontador, EsperaNota
	EsperaSimples, EsperaMontador, EsperaNota = 10*time.Millisecond, time.Hour, time.Hour
	t.Cleanup(func() { EsperaSimples, EsperaMontador, EsperaNota = esperaSimples, esperaMontador, esperaNota })
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "trabalhando"})

	// Nada para mostrar: recusada.
	if status, _ := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem", map[string]any{"cartoes": []map[string]string{{"titulo": " "}}}); status != http.StatusBadRequest {
		t.Fatalf("montagem vazia: %d", status)
	}
	if status, _ := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem", map[string]any{"frase": strings.Repeat("a", 4001)}); status != http.StatusBadRequest {
		t.Fatalf("frase grande demais: %d", status)
	}

	status, m := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem", map[string]any{
		"frase": "  A tela de pedidos já filtra por loja.  ",
		"cartoes": []map[string]string{
			{"titulo": "Feito", "texto": "Filtro por loja e por data."},
			{"titulo": "", "texto": ""},
			{"titulo": "Falta", "texto": "Exportar a lista."},
		},
	})
	cartoes, _ := m["cartoes"].([]any)
	if status != http.StatusOK || m["origem"] != "sua" || m["topico"] != "Nova tela de pedidos" || m["frase"] != "A tela de pedidos já filtra por loja." || len(cartoes) != 2 || m["base"] == "" {
		t.Fatalf("gravada: %d %v", status, m)
	}
	if _, lida := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil); lida["origem"] != "sua" || lida["frase"] != m["frase"] {
		t.Fatalf("lida de volta: %v", lida)
	}

	// A tarefa muda (a nota do dia): a simples refaria a montagem, mas a sua fica.
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": formato.ExemploNotaDaily})
	if _, err := servidor.montarSimples(1, alvoDaDaily(), true, true); err != nil {
		t.Fatal(err)
	}
	servidor.montarComIA(1, alvoDaDaily())
	time.Sleep(100 * time.Millisecond)
	if _, lida := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil); lida["origem"] != "sua" || lida["frase"] != m["frase"] {
		t.Fatalf("a montagem automática trocou a sua: %v", lida)
	}

	// O tópico escrito vale; e a lousa da daily desenha os seus cartões.
	if _, m2 := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem", map[string]any{"topico": "Pedidos por loja", "cartoes": []map[string]string{{"titulo": "Feito"}}}); m2["topico"] != "Pedidos por loja" || m2["frase"] != "" {
		t.Fatalf("com tópico: %v", m2)
	}
	_, lousa := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/perfis/1/daily/lousa", nil)
	achou := false
	for _, e := range lousa["elementos"].([]any) {
		el := e.(map[string]any)
		achou = achou || el["montagem_de"] == 1.0 && el["titulo"] == "Feito"
	}
	if !achou {
		t.Errorf("a lousa da daily não tem o seu cartão: %v", lousa["elementos"])
	}

	// O remontar, pedido pela tela, troca pela simples.
	status, nova := pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/montagem", nil)
	if status != http.StatusOK || nova["origem"] != "simples" {
		t.Fatalf("remontar: %d %v", status, nova)
	}
	if _, lida := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil); lida["origem"] != "simples" {
		t.Fatalf("depois do remontar: %v", lida)
	}
}

func TestLigarImagensAoCartaoMantemAOrigem(t *testing.T) {
	esperaSimples, esperaMontador, esperaNota := EsperaSimples, EsperaMontador, EsperaNota
	EsperaSimples, EsperaMontador, EsperaNota = 10*time.Millisecond, time.Hour, time.Hour
	t.Cleanup(func() { EsperaSimples, EsperaMontador, EsperaNota = esperaSimples, esperaMontador, esperaNota })
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": formato.ExemploNotaDaily})
	pedidoAnexo, _ := http.NewRequest("POST", srv.URL+"/v1/tarefas/1/anexos?origem=captura&legenda=tela", bytes.NewReader(pngPequeno(t)))
	pedidoAnexo.Header.Set("Content-Type", "image/png")
	pedidoAnexo.Header.Set("Authorization", "Bearer "+tokenTela)
	resposta, err := http.DefaultClient.Do(pedidoAnexo)
	if err != nil {
		t.Fatal(err)
	}
	var anexo map[string]any
	json.NewDecoder(resposta.Body).Decode(&anexo)
	resposta.Body.Close()
	if status := resposta.StatusCode; status != http.StatusOK {
		t.Fatalf("anexar: %d %v", status, anexo)
	}
	imagem := int64(anexo["id"].(float64))
	m, err := servidor.montarSimples(1, alvoDaDaily(), false, false)
	if err != nil {
		t.Fatal(err)
	}
	texto := -1
	for i, c := range m.Cartoes {
		if c.Imagem == 0 && c.Titulo != "Falta" {
			texto = i
			break
		}
	}
	if texto < 0 {
		t.Fatalf("sem cartão de texto: %+v", m.Cartoes)
	}

	// Cartão que não existe, imagem de fora e cartão de imagem: recusados.
	for nome, corpo := range map[string]map[string]any{
		"cartão fora":    {"cartao": 99, "imagens": []int64{imagem}},
		"imagem de fora": {"cartao": texto, "imagens": []int64{9999}},
	} {
		if status, _ := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem/imagens", corpo); status != http.StatusBadRequest {
			t.Errorf("%s: %d", nome, status)
		}
	}

	status, lida := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem/imagens", map[string]any{"cartao": texto, "imagens": []int64{imagem}})
	cartoes, _ := lida["cartoes"].([]any)
	if status != http.StatusOK || lida["origem"] != "simples" || len(cartoes) <= texto || fmt.Sprint(cartoes[texto].(map[string]any)["imagens"]) != fmt.Sprintf("[%d]", imagem) {
		t.Fatalf("ligar: %d %v", status, lida)
	}

	// A nota muda e a simples refaz a montagem: a ligação continua no cartão de mesmo título.
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": formato.ExemploNotaDaily + "\n"})
	m, err = servidor.montarSimples(1, alvoDaDaily(), false, false)
	if err != nil {
		t.Fatal(err)
	}
	if len(m.Cartoes) <= texto || len(m.Cartoes[texto].Imagens) != 1 || m.Cartoes[texto].Imagens[0] != imagem {
		t.Errorf("remontada perdeu a ligação: %+v", m.Cartoes)
	}

	// Lista vazia desliga.
	if _, lida := pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/montagem/imagens", map[string]any{"cartao": texto, "imagens": []int64{}}); lida["cartoes"].([]any)[texto].(map[string]any)["imagens"] != nil {
		t.Errorf("desligar: %v", lida)
	}
}

// O agente da tarefa escreve o quadro da reunião com as seções do jeito
// dele (origem "agente"): o núcleo o mantém como mantém o seu; o montar
// pedido pelo agente volta ao quadro feito da nota, na hora, e o responde.
// E a nota mudando com a tarefa em andamento troca o quadro do montador
// pelo simples novo, em vez de deixar o velho até a IA voltar.
func TestAgenteEscreveOQuadroDaReuniao(t *testing.T) {
	// Um "claude" falso: o agente precisa subir para ter o token, e o CI não tem o Claude Code.
	claudeQueAnota(t)
	esperaSimples, esperaMontador, esperaNota := EsperaSimples, EsperaMontador, EsperaNota
	EsperaSimples, EsperaMontador, EsperaNota = 10*time.Millisecond, time.Hour, time.Hour
	t.Cleanup(func() { EsperaSimples, EsperaMontador, EsperaNota = esperaSimples, esperaMontador, esperaNota })
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "trabalhando"})
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	token := lerArquivo(servidor.DirCanal + "/agentes/1.token")

	if status, r := pedirComo(t, token, "GET", srv.URL+"/v1/agente/montagem?reuniao=daily", nil); status != http.StatusOK || len(r["quadros"].([]any)) != 1 || r["quadros"].([]any)[0].(map[string]any)["origem"] != "simples" {
		t.Fatalf("ler o quadro: %d %v", status, r)
	}
	status, m := pedirComo(t, token, "PUT", srv.URL+"/v1/agente/montagem", map[string]any{
		"topico": "Pedidos por loja", "frase": "A tela de pedidos já filtra por loja.",
		"cartoes": []map[string]string{
			{"titulo": "Filtro por loja", "texto": "- Lista filtra pela loja escolhida.\n- Falta o filtro por data."},
			{"titulo": "Falta", "texto": "Exportar a lista."},
		},
	})
	cartoes, _ := m["cartoes"].([]any)
	if status != http.StatusOK || m["origem"] != "agente" || m["topico"] != "Pedidos por loja" || len(cartoes) != 2 {
		t.Fatalf("escrito pelo agente: %d %v", status, m)
	}
	if status, _ := pedirComo(t, token, "PUT", srv.URL+"/v1/agente/montagem", map[string]any{"cartoes": []map[string]string{{"titulo": " "}}}); status != http.StatusBadRequest {
		t.Fatalf("quadro vazio: %d", status)
	}

	// A nota muda: a simples e o montador passam pelo quadro do agente.
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": formato.ExemploNotaDaily})
	if _, err := servidor.montarSimples(1, alvoDaDaily(), true, true); err != nil {
		t.Fatal(err)
	}
	servidor.montarComIA(1, alvoDaDaily())
	time.Sleep(100 * time.Millisecond)
	if _, lida := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil); lida["origem"] != "agente" || lida["topico"] != "Pedidos por loja" {
		t.Fatalf("a montagem automática trocou a do agente: %v", lida)
	}

	// O montar pedido pelo agente refaz da nota agora e responde o quadro.
	status, r := pedirComo(t, token, "POST", srv.URL+"/v1/agente/montagem", map[string]string{"reuniao": "daily"})
	quadros, _ := r["quadros"].([]any)
	var refeita map[string]any
	if len(quadros) == 1 {
		refeita, _ = quadros[0].(map[string]any)
	}
	if status != http.StatusOK || refeita["origem"] != "simples" || refeita["frase"] == "" {
		t.Fatalf("montar pelo agente: %d %v", status, r)
	}

	// O quadro do montador fica enquanto nada muda (o agente falso ainda
	// muda de estado por um instante, daí a espera); a nota mudando com a
	// tarefa em andamento, o simples novo entra na hora.
	esperarAte(t, "a do montador ficar sem mudança", func() bool {
		e, perfil, err := servidor.entradaDaTarefa(t.Context(), 1, alvoDaDaily())
		if err != nil {
			t.Fatal(err)
		}
		doMontador := montagem.Montagem{TarefaID: 1, Reuniao: "daily", Periodo: hoje(), Topico: "Do montador", Frase: "Feita pela IA.", Origem: montagem.OrigemMontador, Base: montagem.Base(e),
			Cartoes: []montagem.Cartao{{Titulo: "Resumo", Texto: "Antes da nota nova."}}}
		if _, err := servidor.guardarMontagem(t.Context(), perfil, doMontador, false, false); err != nil {
			t.Fatal(err)
		}
		lida, err := servidor.montarSimples(1, alvoDaDaily(), false, false)
		return err == nil && lida.Origem == montagem.OrigemMontador
	})
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": "A lista de pedidos filtra por loja.\n- Falta o filtro por data."})
	esperarAte(t, "o simples novo no lugar do montador", func() bool {
		_, lida := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil)
		return lida["origem"] == "simples" && lida["frase"] == "A lista de pedidos filtra por loja."
	})
}

// A daily e a sprint têm cada uma o seu quadro: o da daily sai da nota da
// daily, o da sprint da nota da sprint, com uma seção por linha em negrito e
// todos os itens dela. A lousa da sprint desenha o quadro da sprint. O
// agente lê os dois de uma vez e escreve o de uma reunião só.
func TestQuadroDaSprintSaiDaNotaDaSprint(t *testing.T) {
	// Um "claude" falso: o agente precisa subir para ter o token, e o CI não tem o Claude Code.
	claudeQueAnota(t)
	esperaSimples, esperaMontador, esperaNota := EsperaSimples, EsperaMontador, EsperaNota
	EsperaSimples, EsperaMontador, EsperaNota = 10*time.Millisecond, time.Hour, time.Hour
	t.Cleanup(func() { EsperaSimples, EsperaMontador, EsperaNota = esperaSimples, esperaMontador, esperaNota })
	srv, servidor := servidorComAgentes(t)
	montarTarefas(t, srv.URL)
	pedirComo(t, tokenTela, "PATCH", srv.URL+"/v1/tarefas/1", map[string]string{"coluna": "trabalhando"})
	_, sprints := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/perfis/1/sprints", nil)
	atual := sprints["sprints"].([]any)[0].(map[string]any)
	periodo := atual["inicio"].(string) + ".." + atual["fim"].(string)

	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "daily", "periodo": hoje(), "texto": "Hoje a lista de pedidos ganhou o filtro por data."})
	pedirComo(t, tokenTela, "PUT", srv.URL+"/v1/tarefas/1/notas", map[string]string{"tipo": "sprint", "periodo": periodo, "texto": "A tela de pedidos filtra por loja, status e data.\n\n" +
		"**Filtros**\n1. ✅ Filtro por loja\n2. ✅ Filtro por status\n3. ✅ Filtro por data\n\n**Lista**\n4. ✅ Paginação\n5. ➖ Exportar fica para depois, decidido com o time\n- Falta validar com o cliente."})

	_, daily := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem", nil)
	if daily["reuniao"] != "daily" || daily["frase"] != "Hoje a lista de pedidos ganhou o filtro por data." {
		t.Fatalf("quadro da daily: %v", daily)
	}
	var sprint map[string]any
	esperarAte(t, "o quadro da sprint", func() bool {
		_, sprint = pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem?reuniao=sprint", nil)
		return sprint["frase"] == "A tela de pedidos filtra por loja, status e data."
	})
	var titulos []string
	for _, c := range sprint["cartoes"].([]any) {
		titulos = append(titulos, fmt.Sprint(c.(map[string]any)["titulo"]))
	}
	if sprint["reuniao"] != "sprint" || sprint["periodo"] != periodo || strings.Join(titulos, "|") != "O que mudou|Filtros|Lista|Falta" {
		t.Fatalf("quadro da sprint: %v", sprint)
	}
	if texto := sprint["cartoes"].([]any)[1].(map[string]any)["texto"]; texto != "1. ✅ Filtro por loja\n2. ✅ Filtro por status\n3. ✅ Filtro por data" {
		t.Errorf("seção da sprint: %q", texto)
	}

	// A lousa da sprint desenha o quadro da sprint.
	_, lousa := pedirComo(t, tokenTela, "POST", fmt.Sprintf("%s/v1/sprints/%v/lousa", srv.URL, sprints["atual"]), nil)
	achou := false
	for _, e := range lousa["elementos"].([]any) {
		if el := e.(map[string]any); el["tipo"] == "nota" && el["titulo"] == "Filtros" {
			achou = true
		}
	}
	if !achou {
		t.Errorf("a lousa da sprint não tem a seção da nota da sprint: %v", lousa["elementos"])
	}

	// O agente lê os dois quadros; escreve só o da sprint.
	pedirComo(t, tokenTela, "POST", srv.URL+"/v1/tarefas/1/agentes", map[string]string{"ferramenta": "claude", "papel": "dev"})
	token := lerArquivo(servidor.DirCanal + "/agentes/1.token")
	_, r := pedirComo(t, token, "GET", srv.URL+"/v1/agente/montagem", nil)
	if quadros, _ := r["quadros"].([]any); len(quadros) != 2 || quadros[0].(map[string]any)["reuniao"] != "daily" || quadros[1].(map[string]any)["reuniao"] != "sprint" {
		t.Fatalf("o agente lendo os quadros: %v", r)
	}
	status, escrito := pedirComo(t, token, "PUT", srv.URL+"/v1/agente/montagem", map[string]any{"reuniao": "sprint",
		"cartoes": []map[string]string{{"titulo": "Filtros", "texto": "- ✅ Loja\n- ✅ Status\n- ⏳ Data"}}})
	if status != http.StatusOK || escrito["origem"] != "agente" || escrito["reuniao"] != "sprint" {
		t.Fatalf("o agente escrevendo a sprint: %d %v", status, escrito)
	}
	if _, d := pedirComo(t, tokenTela, "GET", srv.URL+"/v1/tarefas/1/montagem?reuniao=daily", nil); d["origem"] == "agente" {
		t.Error("escrever o quadro da sprint mudou o da daily")
	}
	if status, _ := pedirComo(t, token, "GET", srv.URL+"/v1/agente/montagem?reuniao=semana", nil); status != http.StatusBadRequest {
		t.Errorf("reunião desconhecida: %d", status)
	}
}
