//go:build !windows

package caminho

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestEntreMarcasIgnoraOQueOPerfilEscreve(t *testing.T) {
	saida := []byte("bem-vinda!\n" + marcaInicio + "\n/a:/b\n" + marcaFim + "\ntchau\n")
	if got := entreMarcas(saida); got != "/a:/b" {
		t.Fatalf("entreMarcas = %q", got)
	}
	if got := entreMarcas([]byte("sem marcas")); got != "" {
		t.Fatalf("sem marcas devia dar vazio, deu %q", got)
	}
}

func TestJuntarMantemOrdemSemRepetir(t *testing.T) {
	got := juntar("/login/bin:/usr/bin", "/usr/bin:relativo::/atual/bin", []string{"/extra", "/login/bin"})
	want := "/login/bin:/usr/bin:/atual/bin:/extra"
	if got != want {
		t.Fatalf("juntar = %q, queria %q", got, want)
	}
}

func TestPastasExistentesSoAsQueExistem(t *testing.T) {
	home := t.TempDir()
	if err := os.MkdirAll(filepath.Join(home, ".local", "bin"), 0o700); err != nil {
		t.Fatal(err)
	}
	for _, p := range pastasExistentes(home) {
		if strings.HasPrefix(p, home) && p != filepath.Join(home, ".local", "bin") {
			t.Fatalf("pasta que não existe entrou: %s", p)
		}
	}
	achou := false
	for _, p := range pastasExistentes(home) {
		achou = achou || p == filepath.Join(home, ".local", "bin")
	}
	if !achou {
		t.Fatal("~/.local/bin existe e não entrou")
	}
}

// O caso que motivou o pacote: o programa está numa pasta que só o perfil do
// login põe no PATH, e o núcleo foi aberto com um PATH curto.
func TestCompletarAchaProgramaDoPerfil(t *testing.T) {
	home := t.TempDir()
	bin := filepath.Join(home, "ferramentas", "bin")
	if err := os.MkdirAll(bin, 0o700); err != nil {
		t.Fatal(err)
	}
	programa := filepath.Join(bin, "agente-de-teste")
	if err := os.WriteFile(programa, []byte("#!/bin/sh\n"), 0o700); err != nil {
		t.Fatal(err)
	}
	perfil := "echo ruido-do-perfil\nexport PATH=\"" + bin + ":$PATH\"\n"
	if err := os.WriteFile(filepath.Join(home, ".profile"), []byte(perfil), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("HOME", home)
	t.Setenv("SHELL", "/bin/sh")
	t.Setenv("ENV", "")
	t.Setenv("PATH", "/usr/bin:/bin")

	Completar(context.Background())

	path := os.Getenv("PATH")
	if !strings.HasPrefix(path, bin+":") {
		t.Fatalf("o PATH do perfil devia vir primeiro: %q", path)
	}
	if !strings.Contains(path, "/usr/bin") {
		t.Fatalf("o PATH de antes sumiu: %q", path)
	}
}

func TestCompletarSemShellMantemOPath(t *testing.T) {
	t.Setenv("HOME", t.TempDir())
	t.Setenv("SHELL", "/nao/existe")
	t.Setenv("PATH", "/usr/bin:/bin")
	Completar(context.Background())
	if got := os.Getenv("PATH"); !strings.HasPrefix(got, "/usr/bin:/bin") {
		t.Fatalf("sem shell o PATH devia continuar: %q", got)
	}
}

// Um perfil que deixa um programa em segundo plano segurando a saída não pode
// prender o núcleo: o limite e o WaitDelay soltam.
func TestCompletarNaoTravaComProgramaNoFundo(t *testing.T) {
	home := t.TempDir()
	perfil := "sleep 60 &\n"
	if err := os.WriteFile(filepath.Join(home, ".profile"), []byte(perfil), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("HOME", home)
	t.Setenv("SHELL", "/bin/sh")
	t.Setenv("ENV", "")
	t.Setenv("PATH", "/usr/bin:/bin")
	inicio := time.Now()
	Completar(context.Background())
	if d := time.Since(inicio); d > limite+3*time.Second {
		t.Fatalf("Completar levou %s", d)
	}
	if !strings.Contains(os.Getenv("PATH"), "/usr/bin") {
		t.Fatalf("o PATH de antes sumiu: %q", os.Getenv("PATH"))
	}
}
