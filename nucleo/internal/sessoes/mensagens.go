package sessoes

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
	"os"
	"regexp"
	"strings"
	"time"
)

// Quanto do fim da conversa é lido para mostrar as mensagens (as conversas
// longas passam de dezenas de MB; o começo fica de fora).
const fimDasMensagens = 8 << 20

// Uma linha do arquivo pode ser grande (um resultado de ferramenta inteiro).
const maiorLinha = 16 << 20

// Mensagem é uma fala da conversa, como a tela mostra: o que você mandou, o
// texto do agente ou uma chamada de ferramenta (com o nome e o principal
// argumento). Os resultados das ferramentas e o raciocínio ficam de fora.
type Mensagem struct {
	Tipo      string `json:"tipo"` // "voce", "agente" ou "ferramenta"
	Texto     string `json:"texto,omitempty"`
	Nome      string `json:"nome,omitempty"`
	Argumento string `json:"argumento,omitempty"`
	Hora      string `json:"hora,omitempty"`
}

// Caminho é o arquivo da conversa `id` da pasta de trabalho `dir`.
func Caminho(configuracao, dir, id string) string {
	return PastaDoProjeto(configuracao, dir) + string(os.PathSeparator) + id + ".jsonl"
}

type linhaDoArquivo struct {
	Tipo        string    `json:"type"`
	Meta        bool      `json:"isMeta"`
	Paralela    bool      `json:"isSidechain"`
	Quando      time.Time `json:"timestamp"`
	Compactacao bool      `json:"isCompactSummary"`
	Mensagem    struct {
		Conteudo json.RawMessage `json:"content"`
	} `json:"message"`
}

type parteDoConteudo struct {
	Tipo    string          `json:"type"`
	Texto   string          `json:"text"`
	Nome    string          `json:"name"`
	Entrada json.RawMessage `json:"input"`
}

// Mensagens lê as últimas `maximo` mensagens da conversa no arquivo. Sem o
// arquivo, devolve a lista vazia e os.ErrNotExist.
func Mensagens(caminho string, maximo int) ([]Mensagem, error) {
	return mensagens(caminho, maximo, false)
}

// mensagens lê a conversa principal ou, com `paralela`, a de um subagente
// (o arquivo dele só tem linhas marcadas como paralelas).
func mensagens(caminho string, maximo int, paralela bool) ([]Mensagem, error) {
	arquivo, err := os.Open(caminho)
	if err != nil {
		return []Mensagem{}, err
	}
	defer arquivo.Close()
	info, err := arquivo.Stat()
	if err != nil {
		return []Mensagem{}, err
	}
	inicio := max(info.Size()-fimDasMensagens, 0)
	if _, err := arquivo.Seek(inicio, io.SeekStart); err != nil {
		return []Mensagem{}, err
	}
	leitor := bufio.NewScanner(arquivo)
	leitor.Buffer(make([]byte, 64*1024), maiorLinha)
	lista := []Mensagem{}
	primeira := inicio > 0
	for leitor.Scan() {
		if primeira {
			// Começou no meio de uma linha.
			primeira = false
			continue
		}
		lista = append(lista, daLinha(leitor.Bytes(), paralela)...)
	}
	if len(lista) > maximo {
		lista = lista[len(lista)-maximo:]
	}
	return lista, nil
}

func daLinha(b []byte, paralela bool) []Mensagem {
	if !bytes.Contains(b, []byte(`"message"`)) {
		return nil
	}
	var l linhaDoArquivo
	if json.Unmarshal(b, &l) != nil || l.Meta || l.Paralela != paralela || l.Compactacao {
		return nil
	}
	if l.Tipo != "user" && l.Tipo != "assistant" {
		return nil
	}
	hora := ""
	if !l.Quando.IsZero() {
		hora = l.Quando.Local().Format("15:04")
	}
	var partes []parteDoConteudo
	var solto string
	if json.Unmarshal(l.Mensagem.Conteudo, &solto) == nil {
		partes = []parteDoConteudo{{Tipo: "text", Texto: solto}}
	} else if json.Unmarshal(l.Mensagem.Conteudo, &partes) != nil {
		return nil
	}
	var saida []Mensagem
	for _, p := range partes {
		switch {
		case p.Tipo == "text" && l.Tipo == "user":
			if t := falaSua(p.Texto); t != "" {
				saida = append(saida, Mensagem{Tipo: "voce", Texto: t, Hora: hora})
			}
		case p.Tipo == "text":
			if t := strings.TrimSpace(p.Texto); t != "" {
				saida = append(saida, Mensagem{Tipo: "agente", Texto: t, Hora: hora})
			}
		case p.Tipo == "tool_use" && l.Tipo == "assistant":
			saida = append(saida, Mensagem{Tipo: "ferramenta", Nome: p.Nome, Argumento: argumento(p.Entrada), Hora: hora})
		}
	}
	return saida
}

var (
	colado       = regexp.MustCompile(`</?pasted_content(\s[^>]*)?>`)
	linhasVazias = regexp.MustCompile(`\n{3,}`)
)

// falaSua é o que você escreveu, sem o que o programa juntou à mensagem
// (avisos do sistema, saída de comando, o texto de uma skill).
func falaSua(t string) string {
	// Um texto longo colado vem embrulhado em <pasted_content id="…">: o
	// embrulho sai e o texto fica (sem isso, a mensagem toda sumia por
	// começar com "<").
	t = linhasVazias.ReplaceAllString(colado.ReplaceAllString(t, ""), "\n\n")
	t = strings.TrimSpace(t)
	if i := strings.Index(t, "<system-reminder>"); i >= 0 {
		t = strings.TrimSpace(t[:i])
	}
	switch {
	case t == "",
		strings.HasPrefix(t, "<"),
		strings.HasPrefix(t, "Base directory for this skill"),
		strings.HasPrefix(t, "Caveat:"),
		strings.HasPrefix(t, "[Request interrupted"):
		return ""
	}
	return t
}

// argumento é o que identifica a chamada: o comando, o arquivo, o padrão,
// o endereço ou a descrição, numa linha e curto.
func argumento(entrada json.RawMessage) string {
	var campos map[string]any
	if json.Unmarshal(entrada, &campos) != nil {
		return ""
	}
	for _, chave := range []string{"command", "file_path", "notebook_path", "pattern", "url", "query", "description", "prompt", "skill"} {
		if v, ok := campos[chave].(string); ok && strings.TrimSpace(v) != "" {
			return curto(v)
		}
	}
	return ""
}

func curto(v string) string {
	v = strings.TrimSpace(v)
	if i := strings.IndexByte(v, '\n'); i >= 0 {
		v = strings.TrimSpace(v[:i]) + " …"
	}
	if r := []rune(v); len(r) > 200 {
		v = string(r[:200]) + "…"
	}
	return v
}
