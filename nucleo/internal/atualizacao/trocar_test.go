//go:build unix

package atualizacao

import (
	"encoding/json"
	"fmt"
	"net"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/canal"
)

// trocaPreparada monta o que Preparar deixa, com um núcleo novo que não abre.
func trocaPreparada(t *testing.T) (dir, dirBin, dirDados string) {
	t.Helper()
	// O caminho do socket tem limite de tamanho: uma pasta curta.
	raiz, err := os.MkdirTemp("", "troca")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.RemoveAll(raiz) })
	t.Setenv("COLMEIA_DIR", filepath.Join(raiz, "canal"))
	dirBin, dirDados = filepath.Join(raiz, "bin"), filepath.Join(raiz, "dados")
	dir = filepath.Join(dirDados, "atualizacao")
	for _, d := range []string{filepath.Join(raiz, "canal"), dirBin, filepath.Join(dir, "nova"), filepath.Join(dir, "anterior")} {
		os.MkdirAll(d, 0o700)
	}
	for _, nome := range []string{"colmeia", "colmeia-nucleo", "colmeia-abelha"} {
		os.WriteFile(filepath.Join(dirBin, nome), []byte("#!/bin/sh\n# antigo\nexit 1\n"), 0o755)
		os.WriteFile(filepath.Join(dir, "anterior", nome), []byte("#!/bin/sh\n# antigo\nexit 1\n"), 0o755)
		os.WriteFile(filepath.Join(dir, "nova", nome), []byte("#!/bin/sh\n# novo\nsleep 1\nexit 1\n"), 0o755)
	}
	os.WriteFile(filepath.Join(dirDados, "colmeia.db"), []byte("em uso"), 0o600)
	os.WriteFile(filepath.Join(dir, "anterior", "colmeia.db"), []byte("de antes"), 0o600)
	bruto, _ := json.Marshal(pendente{De: "0.5.0", Para: "0.6.0", DirBin: dirBin, DirDados: dirDados})
	os.WriteFile(filepath.Join(dir, "pendente.json"), bruto, 0o600)
	os.WriteFile(filepath.Join(dir, marcaTroca), []byte(fmt.Sprint(os.Getpid())), 0o600)
	return dir, dirBin, dirDados
}

func escutar(t *testing.T) {
	t.Helper()
	l, err := net.Listen("unix", filepath.Join(os.Getenv("COLMEIA_DIR"), canal.NomeSocket))
	if err != nil {
		t.Error(err)
		return
	}
	t.Cleanup(func() { l.Close() })
}

func conferirInterrompida(t *testing.T, dir, dirBin, dirDados string) {
	t.Helper()
	if b, _ := os.ReadFile(filepath.Join(dirDados, "colmeia.db")); string(b) != "em uso" {
		t.Fatalf("trocou o banco que o outro núcleo usa: %q", b)
	}
	if _, err := os.Stat(filepath.Join(dir, "falhou")); err == nil {
		t.Fatal("a versão nova deixou de ser oferecida")
	}
	if b, _ := os.ReadFile(filepath.Join(dirBin, "colmeia-nucleo")); !strings.Contains(string(b), "antigo") {
		t.Fatalf("programas: %q", b)
	}
	if EmTroca(dirDados) {
		t.Fatal("a marca da troca ficou")
	}
	if a := Novo("0.5.0", dirDados, dirBin).VerAviso(); !strings.Contains(a, "antes de a atualização terminar") {
		t.Fatalf("aviso: %q", a)
	}
}

func TestOutroNucleoAntesDaTroca(t *testing.T) {
	dir, dirBin, dirDados := trocaPreparada(t)
	escutar(t)
	if err := Trocar(dir, 0x7ffffff0, false); err != nil {
		t.Fatal(err)
	}
	conferirInterrompida(t, dir, dirBin, dirDados)
}

func TestOutroNucleoNoMeioDaTroca(t *testing.T) {
	dir, dirBin, dirDados := trocaPreparada(t)
	pronto := make(chan struct{})
	go func() {
		defer close(pronto)
		for range 500 {
			if b, _ := os.ReadFile(filepath.Join(dirBin, "colmeia-nucleo")); strings.Contains(string(b), "novo") {
				escutar(t)
				return
			}
			time.Sleep(5 * time.Millisecond)
		}
	}()
	if err := Trocar(dir, 0x7ffffff0, false); err != nil {
		t.Fatal(err)
	}
	<-pronto
	conferirInterrompida(t, dir, dirBin, dirDados)
}

func TestVersaoQueNaoAbreDevolveOBanco(t *testing.T) {
	dir, _, dirDados := trocaPreparada(t)
	if err := Trocar(dir, 0x7ffffff0, false); err != nil {
		t.Fatal(err)
	}
	if b, _ := os.ReadFile(filepath.Join(dirDados, "colmeia.db")); string(b) != "de antes" {
		t.Fatalf("banco: %q", b)
	}
	if b, _ := os.ReadFile(filepath.Join(dir, "falhou")); string(b) != "0.6.0\n" {
		t.Fatalf("falhou: %q", b)
	}
}

func TestMarcaDaTroca(t *testing.T) {
	dirDados := t.TempDir()
	marca := filepath.Join(dirDados, "atualizacao", marcaTroca)
	os.MkdirAll(filepath.Dir(marca), 0o700)
	if EmTroca(dirDados) {
		t.Fatal("sem marca")
	}
	os.WriteFile(marca, []byte(fmt.Sprint(os.Getpid())), 0o600)
	if !EmTroca(dirDados) {
		t.Fatal("não viu a troca em andamento")
	}
	velha := time.Now().Add(-10 * time.Minute)
	os.Chtimes(marca, velha, velha)
	if EmTroca(dirDados) {
		t.Fatal("uma marca velha impediria a Colmeia de abrir")
	}
	os.WriteFile(marca, []byte("2147483632"), 0o600)
	if EmTroca(dirDados) {
		t.Fatal("contou um programa que já saiu")
	}
}
