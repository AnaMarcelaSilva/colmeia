package pacote

import (
	"bytes"
	"context"
	"errors"
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
)

func TestCifraIdaEVolta(t *testing.T) {
	for _, tam := range []int{0, 10, tamPedaco, tamPedaco + 1, 3*tamPedaco + 77} {
		original := bytes.Repeat([]byte("favo"), tam/4+1)[:tam]
		var buf bytes.Buffer
		w, err := Escrever(&buf, "segredo")
		if err != nil {
			t.Fatal(err)
		}
		w.Write(original)
		w.Close()
		r, err := Ler(bytes.NewReader(buf.Bytes()), "segredo")
		if err != nil {
			t.Fatalf("%d: %v", tam, err)
		}
		lido, err := io.ReadAll(r)
		if err != nil || !bytes.Equal(lido, original) {
			t.Fatalf("%d: volta diferente (%v)", tam, err)
		}
		if _, err := Ler(bytes.NewReader(buf.Bytes()), "outra"); !errors.Is(err, ErrSenha) {
			t.Fatalf("senha errada: %v", err)
		}
		if _, err := Ler(bytes.NewReader(buf.Bytes()), ""); !errors.Is(err, ErrPedeSenha) {
			t.Fatalf("sem senha: %v", err)
		}
		// Cortado no fim: a leitura recusa em vez de devolver menos.
		if tam > tamPedaco {
			r, _ := Ler(bytes.NewReader(buf.Bytes()[:buf.Len()-10]), "segredo")
			if _, err := io.ReadAll(r); !errors.Is(err, ErrCortado) {
				t.Fatalf("cortado: %v", err)
			}
		}
	}
}

func TestLevarETrazer(t *testing.T) {
	ctx := context.Background()
	origem := t.TempDir()
	b, err := dados.Abrir(origem)
	if err != nil {
		t.Fatal(err)
	}
	perfil, _ := b.CriarPerfil(ctx, "Estudo", "escuro")
	outro, _ := b.CriarPerfil(ctx, "Outro", "escuro")
	ws, _ := b.CriarWorkspace(ctx, perfil.ID, "Loja")
	ws2, _ := b.CriarWorkspace(ctx, outro.ID, "Fora")
	pasta := t.TempDir()
	proj, err := b.CriarProjeto(ctx, ws.ID, "loja-web", pasta, "pasta", "main")
	if err != nil {
		t.Fatal(err)
	}
	projFora, _ := b.CriarProjeto(ctx, ws2.ID, "fora", t.TempDir(), "pasta", "main")
	fica, err := b.CriarTarefa(ctx, proj.ID, "Cupom", "", "pasta")
	if err != nil {
		t.Fatal(err)
	}
	sai, _ := b.CriarTarefa(ctx, proj.ID, "Rascunho", "", "pasta")
	b.CriarTarefa(ctx, projFora.ID, "De outro perfil", "", "pasta")
	sha := strings.Repeat("ab", 32)
	if _, err := b.CriarAnexo(ctx, dados.NovoAnexo{Perfil: perfil.ID, Tarefa: fica.ID, Sha256: sha, Largura: 1, Altura: 1, Bytes: 3, Origem: "colagem"}); err != nil {
		t.Fatal(err)
	}
	shaSai := strings.Repeat("cd", 32)
	b.CriarAnexo(ctx, dados.NovoAnexo{Perfil: perfil.ID, Tarefa: sai.ID, Sha256: shaSai, Largura: 1, Altura: 1, Bytes: 3, Origem: "colagem"})
	os.MkdirAll(filepath.Join(origem, "anexos", "1"), 0o700)
	os.WriteFile(filepath.Join(origem, "anexos", "1", sha+".png"), []byte("png"), 0o600)
	os.WriteFile(filepath.Join(origem, "anexos", "1", shaSai+".png"), []byte("png"), 0o600)

	destino := filepath.Join(t.TempDir(), "levar.colmeia")
	o := Opcoes{Filtro: dados.Filtro{Perfis: []int64{perfil.ID}, Fora: []int64{sai.ID}}, Senha: "abelha", Destino: destino}
	m, err := Gerar(ctx, b, origem, "0.5.0", o, nil)
	b.Fechar()
	if err != nil {
		t.Fatal(err)
	}
	if m.Tarefas != 1 || m.Anexos != 1 || len(m.Projetos) != 1 || m.Projetos[0].Nome != "loja-web" {
		t.Fatalf("manifesto: %+v", m)
	}
	// Sem senha de arquivo não leva senhas.
	if _, err := Gerar(ctx, nil, origem, "", Opcoes{Senhas: true, Destino: destino}, nil); !errors.Is(err, ErrSenhaObrigatoria) {
		t.Fatalf("senhas sem senha: %v", err)
	}
	if _, err := LerManifesto(destino, "errada"); !errors.Is(err, ErrSenha) {
		t.Fatalf("senha errada: %v", err)
	}

	// Do outro lado: uma Colmeia nova, com a pasta do projeto em outro lugar.
	novo := t.TempDir()
	vazio, _ := dados.Abrir(novo)
	vazio.Fechar()
	outraPasta := t.TempDir()
	if _, err := Preparar(ctx, novo, destino, "abelha", map[int64]string{proj.ID: outraPasta}, nil); err != nil {
		t.Fatal(err)
	}
	if err := AplicarPendente(novo); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(PastaPendente(novo)); !os.IsNotExist(err) {
		t.Fatal("a pasta da importação ficou")
	}
	if _, err := os.Stat(filepath.Join(novo, "anexos", "1", sha+".png")); err != nil {
		t.Fatal("a imagem da tarefa não veio")
	}
	if _, err := os.Stat(filepath.Join(novo, "anexos", "1", shaSai+".png")); err == nil {
		t.Fatal("a imagem da tarefa deixada para trás veio junto")
	}
	nb, err := dados.Abrir(novo)
	if err != nil {
		t.Fatal(err)
	}
	defer nb.Fechar()
	if err := nb.VerificarHistorico(ctx); err != nil {
		t.Fatalf("histórico: %v", err)
	}
	arvore, _ := nb.ParaLevar(ctx)
	if len(arvore) != 1 || arvore[0].Nome != "Estudo" || len(arvore[0].Workspaces) != 1 || len(arvore[0].Workspaces[0].Tarefas) != 1 || arvore[0].Workspaces[0].Tarefas[0].Titulo != "Cupom" {
		t.Fatalf("trazido: %+v", arvore)
	}
	_, p, _, err := nb.Tarefa(ctx, fica.ID)
	if err != nil || p.Caminho != outraPasta {
		t.Fatalf("pasta do projeto: %q %v", p.Caminho, err)
	}
}
