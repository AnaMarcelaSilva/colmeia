// Package caminho completa o PATH do núcleo com o PATH do login da pessoa.
//
// Aberta pelo menu de apps, a Colmeia herda o PATH da sessão gráfica, que
// não lê o ~/.bashrc nem o ~/.zshrc e só vê ~/.local/bin se a pasta já
// existia no login. Um Claude Code (ou Codex, Gemini, OpenCode) instalado
// depois ficava "não encontrado no sistema" mesmo funcionando no terminal.
package caminho

import (
	"bytes"
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"time"
)

const (
	marcaInicio = "__COLMEIA_PATH_INICIO__"
	marcaFim    = "__COLMEIA_PATH_FIM__"
	// Um shell de login com plugins pesados pode demorar; sem resposta, fica
	// o PATH que já havia mais as pastas conhecidas.
	limite = 4 * time.Second
)

// Pastas onde os instaladores de CLI costumam pôr os programas, relativas à
// home. Entram no fim do PATH, e só as que existem.
var pastasDaHome = []string{
	".local/bin",
	".claude/local",
	".npm-global/bin",
	".bun/bin",
	".cargo/bin",
	".volta/bin",
	".opencode/bin",
	"go/bin",
}

var pastasDoSistema = []string{
	"/usr/local/bin",
	"/opt/homebrew/bin",
}

var trava sync.Mutex

// Completar junta ao PATH do processo o PATH do shell de login e as pastas
// conhecidas que existem. Os programas que o núcleo abre (agentes,
// terminais) herdam o resultado. Pode ser chamada de novo: uma ferramenta
// instalada com a Colmeia aberta aparece sem reiniciar o núcleo.
// No Windows não faz nada: lá o PATH vem do registro, não do shell.
func Completar(ctx context.Context) {
	if runtime.GOOS == "windows" {
		return
	}
	trava.Lock()
	defer trava.Unlock()
	home, _ := os.UserHomeDir()
	doLogin := pathDoLogin(ctx, shell())
	os.Setenv("PATH", juntar(doLogin, os.Getenv("PATH"), pastasExistentes(home)))
}

func shell() string {
	if s := os.Getenv("SHELL"); s != "" {
		return s
	}
	return "/bin/bash"
}

// pathDoLogin pergunta o PATH a um shell de login interativo, como o
// terminal da pessoa abriria (-i para ler o ~/.bashrc, onde instaladores
// como o do Claude Code mandam pôr o PATH). O comando é fixo e as marcas
// separam o PATH do que o perfil escrever na tela. Falhou ou demorou: "".
func pathDoLogin(ctx context.Context, sh string) string {
	ctx, cancelar := context.WithTimeout(ctx, limite)
	defer cancelar()
	comando := "echo " + marcaInicio + "; printenv PATH; echo " + marcaFim
	cmd := exec.CommandContext(ctx, sh, "-l", "-i", "-c", comando)
	cmd.Stdin = nil
	cmd.Stderr = nil
	// Sem terminal: um perfil que pergunte algo não fica esperando.
	cmd.Env = append(os.Environ(), "TERM=dumb")
	// Um programa que o perfil deixa rodando (ssh-agent, tmux) herda a saída
	// e a mantém aberta depois de o shell sair; sem isto o núcleo esperaria
	// por ele para sempre e a Colmeia não abriria.
	cmd.WaitDelay = time.Second
	saida, err := cmd.Output()
	if err != nil && len(saida) == 0 {
		return ""
	}
	return entreMarcas(saida)
}

func entreMarcas(saida []byte) string {
	_, depois, ok := bytes.Cut(saida, []byte(marcaInicio))
	if !ok {
		return ""
	}
	meio, _, ok := bytes.Cut(depois, []byte(marcaFim))
	if !ok {
		return ""
	}
	return strings.TrimSpace(string(meio))
}

func pastasExistentes(home string) []string {
	var lista []string
	if home != "" {
		for _, p := range pastasDaHome {
			lista = append(lista, filepath.Join(home, filepath.FromSlash(p)))
		}
	}
	lista = append(lista, pastasDoSistema...)
	existentes := lista[:0]
	for _, p := range lista {
		if info, err := os.Stat(p); err == nil && info.IsDir() {
			existentes = append(existentes, p)
		}
	}
	return existentes
}

// juntar monta o PATH na ordem: o do login (a ordem que a pessoa escolheu,
// como a do nvm), o que o processo já tinha e as pastas conhecidas, sem
// repetir e sem entradas vazias ou relativas.
func juntar(doLogin, atual string, extras []string) string {
	vistos := map[string]bool{}
	var final []string
	adicionar := func(p string) {
		p = strings.TrimSpace(p)
		if p == "" || !filepath.IsAbs(p) || vistos[p] {
			return
		}
		vistos[p] = true
		final = append(final, p)
	}
	for _, p := range filepath.SplitList(doLogin) {
		adicionar(p)
	}
	for _, p := range filepath.SplitList(atual) {
		adicionar(p)
	}
	for _, p := range extras {
		adicionar(p)
	}
	return strings.Join(final, string(os.PathListSeparator))
}
