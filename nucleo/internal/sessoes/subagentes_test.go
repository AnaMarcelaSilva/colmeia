package sessoes

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

const (
	subPedido    = `{"isSidechain":true,"type":"user","message":{"role":"user","content":"Teste o carrossel"},"timestamp":"2026-12-23T10:00:00Z"}`
	subPedidoAPI = `{"type":"api-request-blob","message":{"role":"user","content":[{"type":"text","text":"Teste o carrossel"}]}}`
	subComando   = `{"isSidechain":true,"type":"assistant","message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash","input":{"command":"npm test"}}]},"timestamp":"2026-12-23T10:01:00Z"}`
	subSaida     = `{"isSidechain":true,"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]},"timestamp":"2026-12-23T10:02:00Z"}`
	subFim       = `{"isSidechain":true,"type":"assistant","message":{"stop_reason":"end_turn","content":[{"type":"text","text":"Passou."}]},"timestamp":"2026-12-23T10:03:00Z"}`
	subSemMotivo = `{"isSidechain":true,"type":"assistant","message":{"stop_reason":null,"content":[{"type":"text","text":"Vou ver."}]},"timestamp":"2026-12-23T10:03:00Z"}`
	subErro      = `{"isSidechain":true,"type":"assistant","isApiErrorMessage":true,"message":{"stop_reason":"stop_sequence","content":[{"type":"text","text":"API Error: 400"}]},"timestamp":"2026-12-23T10:03:00Z"}`
	subParado    = `{"isSidechain":true,"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]},"timestamp":"2026-12-23T10:03:00Z"}`
)

func gravarSub(t *testing.T, conversa, id, meta string, linhas ...string) string {
	t.Helper()
	pasta := PastaDosSubagentes(conversa)
	if err := os.MkdirAll(pasta, 0o700); err != nil {
		t.Fatal(err)
	}
	caminho := filepath.Join(pasta, "agent-"+id+".jsonl")
	if err := os.WriteFile(caminho, []byte(strings.Join(linhas, "\n")+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(pasta, "agent-"+id+".meta.json"), []byte(meta), 0o600); err != nil {
		t.Fatal(err)
	}
	return caminho
}

func TestEstadoDosSubagentes(t *testing.T) {
	aberto := time.Date(2026, 12, 23, 9, 0, 0, 0, time.UTC)
	const meta = `{"agentType":"general-purpose","description":"Carrossel"}`
	for nome, c := range map[string]struct {
		meta   string
		linhas []string
		desde  time.Time
		quer   string
	}{
		"no meio de um comando":        {meta, []string{subPedido, subPedidoAPI, subComando}, aberto, SubagenteRodando},
		"o comando voltou":             {meta, []string{subPedido, subComando, subSaida}, aberto, SubagenteRodando},
		"respondeu":                    {meta, []string{subPedido, subComando, subSaida, subFim}, aberto, SubagenteTerminou},
		"respondeu e ganhou outra":     {meta, []string{subPedido, subFim, subPedido}, aberto, SubagenteRodando},
		"frase sem motivo":             {meta, []string{subPedido, subSemMotivo}, aberto, SubagenteRodando},
		"frase sem motivo, terminado":  {`{"agentType":"x","finished":true}`, []string{subPedido, subSemMotivo}, aberto, SubagenteTerminou},
		"erro da API":                  {meta, []string{subPedido, subErro}, aberto, SubagenteErro},
		"parado por você":              {meta, []string{subPedido, subComando, subParado}, aberto, SubagenteParou},
		"o agente não está aberto":     {meta, []string{subPedido, subComando}, time.Time{}, SubagenteParou},
		"o agente foi aberto de novo":  {meta, []string{subPedido, subComando}, aberto.Add(5 * time.Hour), SubagenteParou},
		"terminou antes de ele fechar": {meta, []string{subPedido, subFim}, time.Time{}, SubagenteTerminou},
	} {
		conversa := filepath.Join(t.TempDir(), "s.jsonl")
		gravarSub(t, conversa, "a1", c.meta, c.linhas...)
		lista := new(Subagentes).Listar(conversa, c.desde)
		if len(lista) != 1 || lista[0].Estado != c.quer {
			t.Errorf("%s: %+v, quer %s", nome, lista, c.quer)
		}
	}
}

func TestSubagentesAcompanhamOArquivo(t *testing.T) {
	aberto := time.Date(2026, 12, 23, 9, 0, 0, 0, time.UTC)
	conversa := filepath.Join(t.TempDir(), "s.jsonl")
	var s Subagentes
	if lista := s.Listar(conversa, aberto); lista == nil || len(lista) != 0 {
		t.Errorf("sem pasta: %v", lista)
	}
	caminho := gravarSub(t, conversa, "a1", `{"agentType":"general-purpose","description":"Carrossel"}`, subPedido, subComando)
	gravarSub(t, conversa, "a2", `{"agentType":"Explore","description":"Cupom"}`, strings.ReplaceAll(subPedido, "T10:", "T11:"), strings.ReplaceAll(subFim, "T10:", "T11:"))
	// Sem o .meta.json (os internos do Claude Code) ou com nome estranho, fica de fora.
	os.WriteFile(filepath.Join(PastaDosSubagentes(conversa), "agent-interno.jsonl"), []byte(subPedido+"\n"), 0o600)
	os.WriteFile(filepath.Join(PastaDosSubagentes(conversa), "agent-a b.meta.json"), []byte(`{}`), 0o600)

	lista := s.Listar(conversa, aberto)
	if len(lista) != 2 || lista[0].ID != "a1" || lista[1].ID != "a2" {
		t.Fatalf("quem roda vem primeiro: %+v", lista)
	}
	a := lista[0]
	if a.Tipo != "general-purpose" || a.Descricao != "Carrossel" || a.Ferramentas != 1 || a.Passo == nil || a.Passo.Argumento != "npm test" || a.Ultima.Sub(a.Inicio) != time.Minute {
		t.Errorf("a1: %+v passo %+v", a, a.Passo)
	}
	// O arquivo cresce, com a última linha ainda pela metade.
	f, _ := os.OpenFile(caminho, os.O_APPEND|os.O_WRONLY, 0o600)
	f.WriteString(subSaida + "\n" + subFim[:40])
	if a := s.Listar(conversa, aberto)[0]; a.ID != "a1" || a.Ultima.Sub(a.Inicio) != 2*time.Minute {
		t.Errorf("pela metade: %+v", a)
	}
	f.WriteString(subFim[40:] + "\n")
	f.Close()
	if a := s.Listar(conversa, aberto)[1]; a.ID != "a1" || a.Estado != SubagenteTerminou || a.Passo.Texto != "Passou." {
		t.Errorf("no fim: %+v", a)
	}

	m, err := MensagensDoSubagente(conversa, "a1", 100)
	if err != nil || len(m) != 3 || m[0].Tipo != "voce" || m[1].Nome != "Bash" || m[2].Texto != "Passou." {
		t.Errorf("conversa: %+v %v", m, err)
	}
	for _, id := range []string{"../s", "a9", "", "a1/../a2"} {
		if _, err := MensagensDoSubagente(conversa, id, 100); !os.IsNotExist(err) {
			t.Errorf("id %q: %v", id, err)
		}
	}
}

// Um link no lugar do arquivo não é seguido.
func TestSubagenteNaoSegueLink(t *testing.T) {
	conversa := filepath.Join(t.TempDir(), "s.jsonl")
	caminho := gravarSub(t, conversa, "a1", `{"agentType":"x"}`, subPedido)
	fora := filepath.Join(t.TempDir(), "fora.jsonl")
	os.Rename(caminho, fora)
	if err := os.Symlink(fora, caminho); err != nil {
		t.Skip("sem links aqui")
	}
	if lista := new(Subagentes).Listar(conversa, time.Now()); len(lista) != 0 {
		t.Errorf("listou: %+v", lista)
	}
	if _, err := MensagensDoSubagente(conversa, "a1", 10); err == nil {
		t.Error("leu pelo link")
	}
}

// SUBAGENTES_REAIS: uma conversa .jsonl do Claude Code, para conferir à mão.
func TestSubagentesReais(t *testing.T) {
	conversa := os.Getenv("SUBAGENTES_REAIS")
	if conversa == "" {
		t.Skip("SUBAGENTES_REAIS não definida")
	}
	for _, a := range new(Subagentes).Listar(conversa, time.Unix(1, 0)) {
		t.Logf("%+v %+v", a, a.Passo)
	}
}
