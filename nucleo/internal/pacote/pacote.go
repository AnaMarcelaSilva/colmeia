// Package pacote leva uma Colmeia para outra: gera o arquivo .colmeia com o
// que foi escolhido (o banco cortado, as imagens, as páginas, os arquivos do
// conhecimento, as conversas do Claude Code e, se pedido, as senhas dos
// bancos e as contas de IA) e, do outro lado, prepara a troca que o núcleo
// faz ao abrir de novo.
package pacote

import (
	"archive/tar"
	"compress/gzip"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"log"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/sessoes"
)

// Manifesto vai no começo do pacote: dá para mostrar o que tem sem abrir tudo.
type Manifesto struct {
	Formato   int                     `json:"formato"`
	Versao    string                  `json:"versao"`
	CriadoEm  string                  `json:"criado_em"`
	Perfis    []string                `json:"perfis"`
	Projetos  []dados.ProjetoNoPacote `json:"projetos"`
	Tarefas   int                     `json:"tarefas"`
	Anexos    int                     `json:"anexos"`
	Paginas   int                     `json:"paginas"`
	Conversas int                     `json:"conversas"`
	Senhas    int                     `json:"senhas"`
	Contas    int                     `json:"contas"`
	Bytes     int64                   `json:"bytes,omitempty"`
}

// Opcoes do que levar além do banco.
type Opcoes struct {
	Filtro    dados.Filtro `json:"filtro"`
	Senhas    bool         `json:"senhas"`
	Contas    bool         `json:"contas"`
	Conversas bool         `json:"conversas"`
	Senha     string       `json:"senha"`
	Destino   string       `json:"destino"`
}

// LerSegredo lê uma senha do chaveiro.
type LerSegredo func(conta string) (string, error)

var ErrSenhaObrigatoria = errors.New("com senhas de banco ou contas de IA, o pacote precisa de uma senha")

// Gerar grava o pacote em o.Destino e devolve o manifesto.
func Gerar(ctx context.Context, banco *dados.Banco, dirDados, versao string, o Opcoes, ler LerSegredo) (Manifesto, error) {
	m := Manifesto{Formato: 1, Versao: versao, CriadoEm: time.Now().Format(time.RFC3339)}
	if (o.Senhas || o.Contas) && o.Senha == "" {
		return m, ErrSenhaObrigatoria
	}
	if o.Destino == "" || !filepath.IsAbs(o.Destino) {
		return m, errors.New("escolha onde salvar o arquivo")
	}
	tmp, err := os.MkdirTemp(dirDados, "pacote-")
	if err != nil {
		return m, err
	}
	defer os.RemoveAll(tmp)
	copia := filepath.Join(tmp, "colmeia.db")
	if err := banco.CopiarPara(ctx, copia); err != nil {
		return m, fmt.Errorf("copiando o banco: %w", err)
	}
	c, err := dados.FiltrarCopia(ctx, copia, o.Filtro)
	if err != nil {
		return m, err
	}
	m.Projetos, m.Tarefas = c.Projetos, c.Tarefas
	if m.Projetos == nil {
		m.Projetos = []dados.ProjetoNoPacote{}
	}
	nomes := map[string]bool{}
	for _, p := range c.Projetos {
		if !nomes[p.Perfil] {
			nomes[p.Perfil] = true
			m.Perfis = append(m.Perfis, p.Perfil)
		}
	}

	parcial := o.Destino + ".parcial"
	arq, err := os.OpenFile(parcial, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o600)
	if err != nil {
		return m, err
	}
	ok := false
	defer func() {
		arq.Close()
		if !ok {
			os.Remove(parcial)
		}
	}()
	cifrado, err := Escrever(arq, o.Senha)
	if err != nil {
		return m, err
	}
	gz := gzip.NewWriter(cifrado)
	tw := tar.NewWriter(gz)

	// Primeiro o que vai junto, para contar; o manifesto entra na frente
	// numa segunda passada barata: as entradas ficam num tar à parte.
	corpo, err := os.CreateTemp(tmp, "corpo-")
	if err != nil {
		return m, err
	}
	defer corpo.Close()
	tc := tar.NewWriter(corpo)
	add := func(nome, origem string) error {
		info, err := os.Stat(origem)
		if err != nil || !info.Mode().IsRegular() {
			return nil // sumiu do disco: segue sem ele
		}
		f, err := os.Open(origem)
		if err != nil {
			return nil
		}
		defer f.Close()
		if err := tc.WriteHeader(&tar.Header{Name: nome, Mode: 0o600, Size: info.Size(), ModTime: info.ModTime(), Typeflag: tar.TypeReg}); err != nil {
			return err
		}
		_, err = io.Copy(tc, f)
		return err
	}
	addBytes := func(nome string, b []byte) error {
		if err := tc.WriteHeader(&tar.Header{Name: nome, Mode: 0o600, Size: int64(len(b)), ModTime: time.Now(), Typeflag: tar.TypeReg}); err != nil {
			return err
		}
		_, err := tc.Write(b)
		return err
	}
	if err := add("colmeia.db", copia); err != nil {
		return m, err
	}
	for _, a := range c.Anexos {
		p := strconv.FormatInt(a.Perfil, 10)
		nome := a.Sha + "." + a.Formato
		if err := add(path.Join("anexos", p, nome), filepath.Join(dirDados, "anexos", p, nome)); err != nil {
			return m, err
		}
		m.Anexos++
	}
	for _, a := range c.Paginas {
		p := strconv.FormatInt(a.Perfil, 10)
		nome := a.Sha + ".html"
		if err := add(path.Join("paginas", p, nome), filepath.Join(dirDados, "paginas", p, nome)); err != nil {
			return m, err
		}
		m.Paginas++
	}
	for _, a := range c.Conhecimento {
		id := strconv.FormatInt(a.ID, 10)
		if err := add(path.Join("conhecimento", id, a.Nome), filepath.Join(dirDados, "conhecimento", id, a.Nome)); err != nil {
			return m, err
		}
	}
	if o.Senhas && len(c.Segredos) > 0 {
		segredos := map[string]string{}
		for _, chave := range c.Segredos {
			if v, err := ler(chave); err == nil && v != "" {
				segredos[chave] = v
			}
		}
		if len(segredos) > 0 {
			b, _ := json.Marshal(segredos)
			if err := addBytes("segredos.json", b); err != nil {
				return m, err
			}
			m.Senhas = len(segredos)
		}
	}
	if o.Contas {
		for _, ct := range c.Contas {
			p := strconv.FormatInt(ct.Perfil, 10)
			raiz := filepath.Join(dirDados, "perfis", p, "contas", ct.Ferramenta)
			err := filepath.WalkDir(raiz, func(caminho string, d fs.DirEntry, err error) error {
				if err != nil || d.IsDir() || !d.Type().IsRegular() {
					return nil
				}
				rel, _ := filepath.Rel(raiz, caminho)
				// As conversas vão à parte (com a pasta trocada se o projeto mudou de lugar).
				if strings.HasPrefix(filepath.ToSlash(rel), "projects/") {
					return nil
				}
				return add(path.Join("contas", p, ct.Ferramenta, filepath.ToSlash(rel)), caminho)
			})
			if err != nil {
				return m, err
			}
			m.Contas++
		}
	}
	if o.Conversas {
		sistema, _ := sessoes.PastaDeConfiguracao("")
		for _, s := range c.Sessoes {
			if !sessoes.IDValido(s.ID) {
				continue
			}
			p := strconv.FormatInt(s.Perfil, 10)
			for rotulo, cfg := range map[string]string{"sistema": sistema, "perfil-" + p: filepath.Join(dirDados, "perfis", p, "contas", "claude")} {
				achados, _ := filepath.Glob(filepath.Join(cfg, "projects", "*", s.ID+".jsonl"))
				for _, a := range achados {
					pasta := filepath.Base(filepath.Dir(a))
					if err := add(path.Join("claude", rotulo, pasta, s.ID+".jsonl"), a); err != nil {
						return m, err
					}
					m.Conversas++
				}
			}
		}
	}
	if err := tc.Close(); err != nil {
		return m, err
	}

	bm, _ := json.MarshalIndent(m, "", "  ")
	if err := tw.WriteHeader(&tar.Header{Name: "manifesto.json", Mode: 0o600, Size: int64(len(bm)), ModTime: time.Now(), Typeflag: tar.TypeReg}); err != nil {
		return m, err
	}
	if _, err := tw.Write(bm); err != nil {
		return m, err
	}
	if _, err := corpo.Seek(0, io.SeekStart); err != nil {
		return m, err
	}
	tr := tar.NewReader(corpo)
	for {
		h, err := tr.Next()
		if err == io.EOF {
			break
		}
		if err != nil {
			return m, err
		}
		if err := tw.WriteHeader(h); err != nil {
			return m, err
		}
		if _, err := io.Copy(tw, tr); err != nil {
			return m, err
		}
	}
	for _, f := range []io.Closer{tw, gz, cifrado} {
		if err := f.Close(); err != nil {
			return m, err
		}
	}
	if err := arq.Sync(); err != nil {
		return m, err
	}
	if info, err := arq.Stat(); err == nil {
		m.Bytes = info.Size()
	}
	// No Windows um arquivo aberto não se renomeia: fecha antes.
	if err := arq.Close(); err != nil {
		return m, err
	}
	corpo.Close()
	if err := os.Rename(parcial, o.Destino); err != nil {
		return m, err
	}
	ok = true
	return m, nil
}

func abrirTar(caminho, senha string) (*tar.Reader, func(), error) {
	f, err := os.Open(caminho)
	if err != nil {
		return nil, nil, err
	}
	r, err := Ler(f, senha)
	if err != nil {
		f.Close()
		return nil, nil, err
	}
	gz, err := gzip.NewReader(r)
	if err != nil {
		f.Close()
		return nil, nil, ErrCortado
	}
	return tar.NewReader(gz), func() { gz.Close(); f.Close() }, nil
}

// LerManifesto abre só o começo do pacote.
func LerManifesto(caminho, senha string) (Manifesto, error) {
	var m Manifesto
	tr, fechar, err := abrirTar(caminho, senha)
	if err != nil {
		return m, err
	}
	defer fechar()
	h, err := tr.Next()
	if err != nil || h.Name != "manifesto.json" || h.Size > 4<<20 {
		return m, ErrCortado
	}
	if err := json.NewDecoder(io.LimitReader(tr, h.Size)).Decode(&m); err != nil {
		return m, ErrCortado
	}
	return m, nil
}

var nomeSeguro = regexp.MustCompile(`^(colmeia\.db|segredos\.json|manifesto\.json|(anexos|paginas)/[0-9]+/[0-9a-f]{64}\.[a-z0-9]+|conhecimento/[0-9]+/[^/]+|contas/[0-9]+/[a-z]+/.+|claude/(sistema|perfil-[0-9]+)/[A-Za-z0-9-]+/[0-9a-f-]{36}\.jsonl)$`)

// PastaPendente é onde o pacote fica preparado até o núcleo abrir de novo.
func PastaPendente(dirDados string) string { return filepath.Join(dirDados, "importacao") }

// GuardarSegredo grava uma senha no chaveiro desta máquina.
type GuardarSegredo func(conta, senha string) error

// Preparar abre o pacote inteiro numa pasta ao lado dos dados, troca as
// pastas dos projetos e marca a importação como pronta para o próximo início.
// As senhas vão direto para o chaveiro e nunca para o disco. Devolve quantas
// senhas foram guardadas.
func Preparar(ctx context.Context, dirDados, caminho, senha string, pastas map[int64]string, guardar GuardarSegredo) (int, error) {
	m, err := LerManifesto(caminho, senha)
	if err != nil {
		return 0, err
	}
	tmp := PastaPendente(dirDados) + ".tmp"
	os.RemoveAll(tmp)
	if err := os.MkdirAll(tmp, 0o700); err != nil {
		return 0, err
	}
	ok := false
	defer func() {
		if !ok {
			os.RemoveAll(tmp)
		}
	}()
	tr, fechar, err := abrirTar(caminho, senha)
	if err != nil {
		return 0, err
	}
	defer fechar()
	guardadas := 0
	temBanco := false
	for {
		h, err := tr.Next()
		if err == io.EOF {
			break
		}
		if err != nil {
			return 0, ErrCortado
		}
		if h.Typeflag != tar.TypeReg || !nomeSeguro.MatchString(h.Name) || strings.Contains(h.Name, "..") {
			return 0, fmt.Errorf("o pacote tem um arquivo fora do lugar: %q", h.Name)
		}
		switch h.Name {
		case "manifesto.json":
			continue
		case "segredos.json":
			var segredos map[string]string
			if err := json.NewDecoder(io.LimitReader(tr, 1<<20)).Decode(&segredos); err != nil {
				return 0, ErrCortado
			}
			for conta, v := range segredos {
				if guardar != nil && guardar(conta, v) == nil {
					guardadas++
				}
			}
			continue
		case "colmeia.db":
			temBanco = true
		}
		destino := filepath.Join(tmp, filepath.FromSlash(h.Name))
		if err := os.MkdirAll(filepath.Dir(destino), 0o700); err != nil {
			return 0, err
		}
		f, err := os.OpenFile(destino, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o600)
		if err != nil {
			return 0, err
		}
		_, err = io.Copy(f, tr)
		f.Close()
		if err != nil {
			return 0, ErrCortado
		}
	}
	if !temBanco {
		return 0, ErrCortado
	}
	// O banco que chega pode ser de uma versão anterior: abrir aqui já o
	// migra e confere que ele abre antes de trocar o desta máquina.
	b, err := dados.Abrir(tmp)
	if err != nil {
		return 0, fmt.Errorf("o banco do pacote não abriu: %w", err)
	}
	b.Fechar()
	novas := map[int64]string{}
	mudancas := map[string]string{}
	for _, p := range m.Projetos {
		if novo, ok := pastas[p.ID]; ok && novo != "" && novo != p.Caminho {
			novas[p.ID] = novo
			mudancas[p.Caminho] = novo
		}
	}
	if err := dados.TrocarCaminhos(ctx, filepath.Join(tmp, "colmeia.db"), novas); err != nil {
		return 0, err
	}
	bm, _ := json.Marshal(mudancas)
	if err := os.WriteFile(filepath.Join(tmp, "caminhos.json"), bm, 0o600); err != nil {
		return 0, err
	}
	if err := os.WriteFile(filepath.Join(tmp, "pronto"), []byte(m.CriadoEm+"\n"), 0o600); err != nil {
		return 0, err
	}
	os.RemoveAll(PastaPendente(dirDados))
	if err := os.Rename(tmp, PastaPendente(dirDados)); err != nil {
		return 0, err
	}
	ok = true
	return guardadas, nil
}

var naoAlfanumerico = regexp.MustCompile(`[^A-Za-z0-9]`)

// AplicarPendente roda no início do núcleo, antes de abrir o banco: se há uma
// importação pronta, guarda o banco de agora ao lado e põe o do pacote, com
// as imagens, páginas, arquivos, contas e conversas.
func AplicarPendente(dirDados string) error {
	pendente := PastaPendente(dirDados)
	if _, err := os.Stat(filepath.Join(pendente, "pronto")); err != nil {
		return nil
	}
	carimbo := time.Now().Format("20060102-150405")
	banco := filepath.Join(dirDados, "colmeia.db")
	for _, sufixo := range []string{"", "-wal", "-shm"} {
		if _, err := os.Stat(banco + sufixo); err == nil {
			if err := os.Rename(banco+sufixo, filepath.Join(dirDados, "colmeia.db.antes-importar-"+carimbo+sufixo)); err != nil {
				return err
			}
		}
	}
	if err := os.Rename(filepath.Join(pendente, "colmeia.db"), banco); err != nil {
		return err
	}
	for _, nome := range []string{"colmeia.db-wal", "colmeia.db-shm"} {
		if _, err := os.Stat(filepath.Join(pendente, nome)); err == nil {
			os.Rename(filepath.Join(pendente, nome), filepath.Join(dirDados, nome))
		}
	}
	for _, pasta := range []string{"anexos", "paginas", "conhecimento"} {
		if err := juntar(filepath.Join(pendente, pasta), filepath.Join(dirDados, pasta)); err != nil {
			return err
		}
	}
	contas, _ := os.ReadDir(filepath.Join(pendente, "contas"))
	for _, p := range contas {
		if err := juntar(filepath.Join(pendente, "contas", p.Name()), filepath.Join(dirDados, "perfis", p.Name(), "contas")); err != nil {
			return err
		}
	}
	var mudancas map[string]string
	if b, err := os.ReadFile(filepath.Join(pendente, "caminhos.json")); err == nil {
		json.Unmarshal(b, &mudancas)
	}
	sistema, _ := sessoes.PastaDeConfiguracao("")
	rotulos, _ := os.ReadDir(filepath.Join(pendente, "claude"))
	for _, r := range rotulos {
		cfg := sistema
		if p, ok := strings.CutPrefix(r.Name(), "perfil-"); ok {
			cfg = filepath.Join(dirDados, "perfis", p, "contas", "claude")
		}
		if cfg == "" {
			continue
		}
		pastas, _ := os.ReadDir(filepath.Join(pendente, "claude", r.Name()))
		for _, pasta := range pastas {
			nome := pasta.Name()
			for antes, depois := range mudancas {
				if a := naoAlfanumerico.ReplaceAllString(antes, "-"); strings.HasPrefix(nome, a) {
					nome = naoAlfanumerico.ReplaceAllString(depois, "-") + strings.TrimPrefix(nome, a)
					break
				}
			}
			if err := juntar(filepath.Join(pendente, "claude", r.Name(), pasta.Name()), filepath.Join(cfg, "projects", nome)); err != nil {
				return err
			}
		}
	}
	log.Printf("importação aplicada; o banco de antes ficou em colmeia.db.antes-importar-%s", carimbo)
	return os.RemoveAll(pendente)
}

// juntar copia a árvore `de` para `para` sem passar por cima do que já existe.
func juntar(de, para string) error {
	return filepath.WalkDir(de, func(caminho string, d fs.DirEntry, err error) error {
		if err != nil {
			if os.IsNotExist(err) {
				return nil
			}
			return err
		}
		rel, _ := filepath.Rel(de, caminho)
		alvo := filepath.Join(para, rel)
		if d.IsDir() {
			return os.MkdirAll(alvo, 0o700)
		}
		if _, err := os.Stat(alvo); err == nil {
			return nil
		}
		if err := os.Rename(caminho, alvo); err == nil {
			return nil
		}
		origem, err := os.Open(caminho)
		if err != nil {
			return err
		}
		defer origem.Close()
		f, err := os.OpenFile(alvo, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0o600)
		if err != nil {
			return err
		}
		_, err = io.Copy(f, origem)
		if e := f.Close(); err == nil {
			err = e
		}
		return err
	})
}
