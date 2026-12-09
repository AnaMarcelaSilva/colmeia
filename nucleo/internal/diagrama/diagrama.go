// Package diagrama desenha os diagramas que a aba Arquivos mostra: os
// blocos mermaid e os .mmd com o próprio Mermaid, os .drawio com o
// visualizador do draw.io e os PlantUML com o plantuml da máquina. Quem
// desenha é o Chrome sem janela da Colmeia (navegador.Desenhista); as
// bibliotecas vão dentro do núcleo, então nada sai para a rede.
//
// O visual segue o do Archify: um cartão com a grade fina, as caixas com a
// borda colorida e o fundo tingido, grupos tracejados e setas cinza, no
// tema escuro ou no claro.
package diagrama

import (
	"bytes"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"embed"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
)

//go:embed recursos
var recursos embed.FS

// Linguas aceitas, já normalizadas.
const (
	Mermaid  = "mermaid"
	PlantUML = "plantuml"
	Drawio   = "drawio"
)

// MaxTexto do diagrama (o .drawio pode ser grande).
const MaxTexto = 2 << 20

var (
	ErrLingua      = errors.New("Esse tipo de diagrama a Colmeia não desenha")
	ErrSemPlantUML = errors.New("O PlantUML não está instalado. Instale o pacote plantuml (ou aponte COLMEIA_PLANTUML para o plantuml.jar, com o Java)")
	ErrGrande      = errors.New("O diagrama é grande demais para desenhar")
)

// Normalizar devolve a língua pelo nome do bloco ou pela extensão do
// arquivo ("" quando não é diagrama).
func Normalizar(l string) string {
	switch strings.ToLower(strings.TrimPrefix(strings.TrimSpace(l), ".")) {
	case "mermaid", "mmd":
		return Mermaid
	case "plantuml", "puml", "pu", "uml":
		return PlantUML
	case "drawio", "dio":
		return Drawio
	}
	return ""
}

// Pedido de um desenho.
type Pedido struct {
	Lingua  string `json:"lingua"`
	Texto   string `json:"texto"`
	Tema    string `json:"tema"`
	Largura int    `json:"largura"`
}

// Desenho junta o Chrome sem janela, os modelos e um cache pequeno.
type Desenho struct {
	Desenhista *navegador.Desenhista

	mu     sync.Mutex
	cache  map[[32]byte]navegador.Imagem
	ordem  [][32]byte
	modelo map[string]string
}

// Quantos desenhos ficam guardados (o mesmo documento aberto de novo não
// desenha de novo).
const tamanhoCache = 48

// Desenhar devolve o PNG do diagrama.
func (d *Desenho) Desenhar(ctx context.Context, p Pedido) (navegador.Imagem, error) {
	p.Lingua = Normalizar(p.Lingua)
	if p.Lingua == "" {
		return navegador.Imagem{}, ErrLingua
	}
	if len(p.Texto) > MaxTexto {
		return navegador.Imagem{}, ErrGrande
	}
	if p.Tema != "claro" {
		p.Tema = "escuro"
	}
	p.Largura = min(max(p.Largura, 240), 2400)
	chave := sha256.Sum256([]byte(p.Lingua + "\x00" + p.Tema + "\x00" + fmt.Sprint(p.Largura) + "\x00" + p.Texto))
	d.mu.Lock()
	if img, ok := d.cache[chave]; ok {
		d.mu.Unlock()
		return img, nil
	}
	d.mu.Unlock()
	tipo, entrada := p.Lingua, p.Texto
	if p.Lingua == PlantUML {
		svg, err := plantuml(ctx, p.Texto, p.Tema)
		if err != nil {
			return navegador.Imagem{}, err
		}
		tipo, entrada = "svg", svg
	}
	modelo, err := d.modeloDe(tipo)
	if err != nil {
		return navegador.Imagem{}, err
	}
	argumentos, _ := json.Marshal([]string{entrada, p.Tema})
	script := "window.desenhar(..." + string(argumentos) + ")"
	img, err := d.Desenhista.Desenhar(ctx, tipo, modelo, script, p.Largura)
	if err != nil {
		return navegador.Imagem{}, err
	}
	d.mu.Lock()
	if d.cache == nil {
		d.cache = map[[32]byte]navegador.Imagem{}
	}
	d.cache[chave] = img
	d.ordem = append(d.ordem, chave)
	if len(d.ordem) > tamanhoCache {
		delete(d.cache, d.ordem[0])
		d.ordem = d.ordem[1:]
	}
	d.mu.Unlock()
	return img, nil
}

// modeloDe monta (uma vez) o HTML do tipo: o modelo com a fonte, a
// biblioteca e o script de desenhar.
func (d *Desenho) modeloDe(tipo string) (string, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if m, ok := d.modelo[tipo]; ok {
		return m, nil
	}
	base, err := recursos.ReadFile("recursos/modelo.html")
	if err != nil {
		return "", err
	}
	fonte, err := recursos.ReadFile("recursos/JetBrainsMono-Regular.ttf")
	if err != nil {
		return "", err
	}
	var biblioteca, script string
	switch tipo {
	case Mermaid:
		biblioteca, err = descomprimir("recursos/mermaid.min.js.gz")
		script = "mermaid.js"
	case Drawio:
		biblioteca, err = descomprimir("recursos/drawio-viewer.min.js.gz")
		script = "drawio.js"
	default:
		script = "svg.js"
	}
	if err != nil {
		return "", err
	}
	codigo, err := recursos.ReadFile("recursos/" + script)
	if err != nil {
		return "", err
	}
	m := strings.NewReplacer(
		"{{FONTE}}", base64.StdEncoding.EncodeToString(fonte),
		"{{BIBLIOTECA}}", biblioteca,
		"{{SCRIPT}}", string(codigo),
	).Replace(string(base))
	if d.modelo == nil {
		d.modelo = map[string]string{}
	}
	d.modelo[tipo] = m
	return m, nil
}

func descomprimir(nome string) (string, error) {
	f, err := recursos.Open(nome)
	if err != nil {
		return "", err
	}
	defer f.Close()
	z, err := gzip.NewReader(f)
	if err != nil {
		return "", err
	}
	b, err := io.ReadAll(z)
	return string(b), err
}

// Os skinparams do PlantUML no jeito do Archify, por tema.
var skinPlantUML = map[string]string{
	"escuro": `skinparam backgroundColor transparent
skinparam shadowing false
skinparam roundCorner 12
skinparam defaultFontName "JetBrains Mono"
skinparam defaultFontColor #e2e8f0
skinparam ArrowColor #64748b
skinparam ArrowFontColor #94a3b8
skinparam SequenceLifeLineBorderColor #475569
skinparam NoteBackgroundColor #2a2416
skinparam NoteBorderColor #fbbf24
skinparam PackageBorderColor #fbbf24
skinparam PackageFontColor #fbbf24
skinparam DatabaseBackgroundColor #1e1a33
skinparam DatabaseBorderColor #a78bfa
`,
	"claro": `skinparam backgroundColor transparent
skinparam shadowing false
skinparam roundCorner 12
skinparam defaultFontName "JetBrains Mono"
skinparam defaultFontColor #0f172a
skinparam ArrowColor #94a3b8
skinparam ArrowFontColor #475569
skinparam SequenceLifeLineBorderColor #cbd5e1
skinparam NoteBackgroundColor #fef6e4
skinparam NoteBorderColor #d97706
skinparam PackageBorderColor #d97706
skinparam PackageFontColor #b45309
skinparam DatabaseBackgroundColor #f1ebfd
skinparam DatabaseBorderColor #7c3aed
`,
}

// Caixas do PlantUML: o ciano do Archify (borda) com o fundo tingido.
var caixasPlantUML = []string{"Class", "Component", "Participant", "Actor", "Usecase", "Rectangle", "Node", "Activity", "State", "Interface", "Object", "Entity", "Queue", "Cloud", "Frame", "Card", "Agent", "Boundary", "Control", "Collections"}

func skin(tema string) string {
	fundo, borda := "#0f2a33", "#22d3ee"
	if tema == "claro" {
		fundo, borda = "#e6f6f9", "#0891b2"
	}
	var b strings.Builder
	b.WriteString(skinPlantUML[tema])
	for _, c := range caixasPlantUML {
		fmt.Fprintf(&b, "skinparam %sBackgroundColor %s\nskinparam %sBorderColor %s\n", c, fundo, c, borda)
	}
	return b.String()
}

// comSkin põe os skinparams logo depois do @start (ou embrulha o texto).
func comSkin(texto, tema string) string {
	linhas := strings.Split(strings.ReplaceAll(texto, "\r\n", "\n"), "\n")
	for i, l := range linhas {
		if strings.HasPrefix(strings.TrimSpace(l), "@start") {
			return strings.Join(linhas[:i+1], "\n") + "\n" + skin(tema) + strings.Join(linhas[i+1:], "\n")
		}
	}
	return "@startuml\n" + skin(tema) + texto + "\n@enduml\n"
}

// comandoPlantUML acha o plantuml: COLMEIA_PLANTUML (o .jar, com o java, ou
// um executável) ou o plantuml do PATH.
func comandoPlantUML() (string, []string, error) {
	if v := os.Getenv("COLMEIA_PLANTUML"); v != "" {
		if strings.HasSuffix(strings.ToLower(v), ".jar") {
			java, err := exec.LookPath("java")
			if err != nil {
				return "", nil, ErrSemPlantUML
			}
			return java, []string{"-Djava.awt.headless=true", "-jar", filepath.Clean(v)}, nil
		}
		if c, err := exec.LookPath(v); err == nil {
			return c, nil, nil
		}
		return "", nil, ErrSemPlantUML
	}
	c, err := exec.LookPath("plantuml")
	if err != nil {
		return "", nil, ErrSemPlantUML
	}
	return c, nil, nil
}

// plantuml roda o PlantUML (SVG pela entrada padrão), sem incluir arquivos
// nem buscar endereços (o perfil de segurança SANDBOX).
func plantuml(ctx context.Context, texto, tema string) (string, error) {
	cmd, args, err := comandoPlantUML()
	if err != nil {
		return "", err
	}
	ctx, cancelar := context.WithTimeout(ctx, 30*time.Second)
	defer cancelar()
	c := exec.CommandContext(ctx, cmd, append(args, "-tsvg", "-pipe", "-charset", "UTF-8", "-nometadata")...)
	c.Env = append(os.Environ(), "PLANTUML_SECURITY_PROFILE=SANDBOX", "JAVA_TOOL_OPTIONS=-Djava.awt.headless=true")
	c.Stdin = strings.NewReader(comSkin(texto, tema))
	var saida, erro bytes.Buffer
	c.Stdout, c.Stderr = &saida, &erro
	if err := c.Run(); err != nil && saida.Len() == 0 {
		msg := strings.TrimSpace(erro.String())
		if msg == "" {
			msg = err.Error()
		}
		return "", navegador.ErrDesenho{Motivo: "O PlantUML não desenhou: " + primeiraLinha(msg)}
	}
	return saida.String(), nil
}

func primeiraLinha(s string) string {
	if i := strings.IndexByte(s, '\n'); i >= 0 {
		return s[:i]
	}
	return s
}
