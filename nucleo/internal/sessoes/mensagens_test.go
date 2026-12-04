package sessoes

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestMensagensDaConversa(t *testing.T) {
	linhas := []string{
		`{"type":"user","message":{"role":"user","content":"Analise a planilha"},"timestamp":"2026-11-26T14:19:41Z"}`,
		`{"type":"user","isMeta":true,"message":{"content":"meta"}}`,
		`{"type":"user","message":{"content":[{"type":"text","text":"Base directory for this skill: /x"}]}}`,
		`{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"..."}]}}`,
		`{"type":"assistant","message":{"content":[{"type":"text","text":"Estou lendo as abas."}]}}`,
		`{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"ls\nwc -l","description":"Lista"}}]}}`,
		`{"type":"user","message":{"content":[{"type":"tool_result","content":"saida"}]}}`,
		`{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"de um subagente"}]}}`,
		`{"type":"assistant","message":{"content":[{"type":"text","text":"Pronto.\n\n| a | b |\n|---|---|\n| 1 | 2 |"}]}}`,
		`{"type":"mode","mode":"auto"}`,
		`não é json`,
	}
	caminho := filepath.Join(t.TempDir(), "s.jsonl")
	if err := os.WriteFile(caminho, []byte(strings.Join(linhas, "\n")+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	m, err := Mensagens(caminho, 100)
	if err != nil {
		t.Fatal(err)
	}
	if len(m) != 4 {
		t.Fatalf("mensagens: %+v", m)
	}
	if m[0].Tipo != "voce" || m[0].Texto != "Analise a planilha" || m[0].Hora == "" {
		t.Errorf("sua: %+v", m[0])
	}
	if m[1].Tipo != "agente" || m[1].Texto != "Estou lendo as abas." {
		t.Errorf("agente: %+v", m[1])
	}
	if m[2].Tipo != "ferramenta" || m[2].Nome != "Bash" || m[2].Argumento != "ls …" {
		t.Errorf("ferramenta: %+v", m[2])
	}
	if !strings.Contains(m[3].Texto, "| 1 | 2 |") {
		t.Errorf("tabela: %+v", m[3])
	}
	if m, _ := Mensagens(caminho, 2); len(m) != 2 || m[1].Texto[:6] != "Pronto" {
		t.Errorf("máximo: %+v", m)
	}
	if _, err := Mensagens(filepath.Join(t.TempDir(), "nao.jsonl"), 10); !os.IsNotExist(err) {
		t.Errorf("sem arquivo: %v", err)
	}
}

func TestMensagensDaConversaReal(t *testing.T) {
	caminho := os.Getenv("SESSAO_REAL")
	if caminho == "" {
		t.Skip("SESSAO_REAL não definida")
	}
	m, err := Mensagens(caminho, 400)
	if err != nil {
		t.Fatal(err)
	}
	for _, x := range m {
		t.Logf("%s %s %s %.80q", x.Hora, x.Tipo, x.Nome+" "+x.Argumento, x.Texto)
	}
}

func TestTextoColadoAparece(t *testing.T) {
	casos := map[string]string{
		"\n\n<pasted_content id=\"a389\">\nlinha 1\nlinha 2\n</pasted_content id=\"a389\">\n":                "linha 1\nlinha 2",
		"Veja isto:\n\n<pasted_content id=\"b1\">\ntexto grande\n</pasted_content id=\"b1\">\n\nO que acha?": "Veja isto:\n\ntexto grande\n\nO que acha?",
		"<system-reminder>aviso</system-reminder>":                                                           "",
	}
	for entrada, quer := range casos {
		if veio := falaSua(entrada); veio != quer {
			t.Errorf("falaSua(%q) = %q, quer %q", entrada, veio, quer)
		}
	}
}
