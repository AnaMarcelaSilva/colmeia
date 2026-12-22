package sessoes

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// chamada é a linha da conversa em que o agente usa uma ferramenta.
func chamada(nome string, entrada map[string]any) string {
	b, _ := json.Marshal(map[string]any{"type": "assistant", "timestamp": "2026-12-22T12:00:00Z",
		"message": map[string]any{"content": []any{map[string]any{"type": "tool_use", "name": nome, "input": entrada}}}})
	return string(b) + "\n"
}

func acrescentar(t *testing.T, caminho, texto string) {
	t.Helper()
	f, err := os.OpenFile(caminho, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	if _, err := f.WriteString(texto); err != nil {
		t.Fatal(err)
	}
}

func TestPlanoAoLadoDaConversa(t *testing.T) {
	dir, config := t.TempDir(), t.TempDir()
	conversa, arquivo := filepath.Join(dir, "s.jsonl"), filepath.Join(dir, "plan-for-review.md")
	var planos Planos
	if _, tem := planos.Ler(config, conversa); tem {
		t.Fatal("sem conversa não há plano")
	}
	acrescentar(t, conversa, `{"type":"user","message":{"content":"oi"}}`+"\n"+chamada("Write", map[string]any{"file_path": filepath.Join(dir, "main.go"), "content": "plans"}))
	if p, tem := planos.Ler(config, conversa); tem {
		t.Fatalf("outro arquivo não é plano: %+v", p)
	}
	// Uma linha pela metade espera o resto.
	linha := chamada("Write", map[string]any{"file_path": arquivo, "content": "# Cupom\n- limitar"})
	acrescentar(t, conversa, linha[:40])
	if _, tem := planos.Ler(config, conversa); tem {
		t.Fatal("a linha ainda não acabou")
	}
	acrescentar(t, conversa, linha[40:])
	// O arquivo como está agora vale mais que a conversa.
	os.WriteFile(arquivo, []byte("# Cupom\n- do arquivo"), 0o600)
	if p, tem := planos.Ler(config, conversa); !tem || p.Texto != "# Cupom\n- do arquivo" || p.Cortado || p.Alterado.IsZero() {
		t.Fatalf("do arquivo: %v %+v", tem, p)
	}
	// Sem o arquivo, o plano remontado com as edições.
	os.Remove(arquivo)
	acrescentar(t, conversa, chamada("Edit", map[string]any{"file_path": arquivo, "old_string": "limitar", "new_string": "limitar ao subtotal"}))
	if p, tem := planos.Ler(config, conversa); !tem || p.Texto != "# Cupom\n- limitar ao subtotal" || p.Alterado.IsZero() {
		t.Fatalf("da conversa: %v %+v", tem, p)
	}
	// A conversa trocada por outra menor começa de novo.
	os.WriteFile(conversa, []byte(`{"type":"user"}`+"\n"), 0o600)
	if _, tem := planos.Ler(config, conversa); tem {
		t.Fatal("o plano era da conversa de antes")
	}
}

func TestPlanoDoModoDePlanejamento(t *testing.T) {
	config := t.TempDir()
	conversa, arquivo := filepath.Join(config, "s.jsonl"), filepath.Join(config, "plans", "um-plano.md")
	os.MkdirAll(filepath.Dir(arquivo), 0o700)
	os.WriteFile(arquivo, []byte("# Do arquivo"), 0o600)
	var planos Planos
	acrescentar(t, conversa, chamada("ExitPlanMode", map[string]any{"plan": "# Da chamada"}))
	if p, _ := planos.Ler(config, conversa); p.Texto != "# Da chamada" || p.Vez != 1 {
		t.Fatalf("da chamada: %+v", p)
	}
	acrescentar(t, conversa, chamada("Write", map[string]any{"file_path": arquivo, "content": "x"})+chamada("ExitPlanMode", map[string]any{}))
	if p, _ := planos.Ler(config, conversa); p.Texto != "# Do arquivo" || p.Vez != 3 {
		t.Fatalf("do arquivo: %+v", p)
	}
}

func TestPlanoSoAbreArquivoDePlano(t *testing.T) {
	config := t.TempDir()
	base := filepath.Join(config, "x")
	for caminho, vale := range map[string]bool{
		filepath.Join(base, "plan-for-review.md"):         true,
		filepath.Join(base, "plan-for-review-2.md"):       true,
		filepath.Join(config, "plans", "a.md"):            true,
		filepath.Join(config, "plans", "a.json"):          false,
		filepath.Join(config, "plans", "fundo", "a.md"):   false,
		filepath.Join(base, "segredos.md"):                false,
		"plan-for-review.md":                              false,
		filepath.Join(config, "plans") + "/../segredo.md": false,
		"": false,
	} {
		if arquivoDePlano(config, caminho) != vale {
			t.Errorf("%q: esperava %v", caminho, vale)
		}
	}
	if texto, cortado := cortarPlano(strings.Repeat("a", MaxPlano-1) + "ção"); !cortado || len(texto) != MaxPlano-1 {
		t.Errorf("corte: %d %v", len(texto), cortado)
	}
}
