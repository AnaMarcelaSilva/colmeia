package sessoes

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"
)

// Estados de um subagente, pelo que a conversa dele diz.
const (
	SubagenteRodando  = "rodando"
	SubagenteTerminou = "terminou"
	SubagenteParou    = "parou"
	SubagenteErro     = "erro"
)

// MaxSubagentes é quantos vão para a tela, os mais recentes.
const MaxSubagentes = 100

// Subagente é um agente que o Claude Code abriu dentro da conversa (em
// segundo plano ou não), lido dos arquivos que ele guarda ao lado dela.
type Subagente struct {
	ID        string
	Tipo      string // "general-purpose", "Explore"…
	Descricao string
	Estado    string
	Inicio    time.Time
	// Ultima é a hora da última linha da conversa dele: com o subagente
	// rodando, há quanto tempo não acontece nada.
	Ultima time.Time
	// Passo é a última coisa que ele fez ou disse.
	Passo *Mensagem
	// Ferramentas conta as chamadas que ele fez.
	Ferramentas int
}

// Subagentes lê os subagentes de cada conversa. Os arquivos crescem até
// vários MB, então cada leitura continua de onde a anterior parou.
type Subagentes struct {
	mu   sync.Mutex
	lido map[string]*rastroSub
}

type rastroSub struct {
	lido        int64
	inicio      time.Time
	ultima      time.Time
	passo       *Mensagem
	ferramentas int
	estado      string
	// semFim: a última linha é uma frase do agente sem o motivo da parada;
	// quem diz se acabou é o .meta.json.
	semFim bool
}

var idDeSubagente = regexp.MustCompile(`^[A-Za-z0-9_-]{1,100}$`)

// PastaDosSubagentes fica ao lado do arquivo da conversa.
func PastaDosSubagentes(conversa string) string {
	return filepath.Join(strings.TrimSuffix(conversa, ".jsonl"), "subagents")
}

// Listar devolve os subagentes da conversa, os que rodam primeiro e depois
// os mais recentes. `desde` é quando o programa do agente abriu (zero: não
// está aberto): um subagente vive dentro dele, então o que ficou sem fim
// antes disso parou junto.
func (s *Subagentes) Listar(conversa string, desde time.Time) []Subagente {
	pasta := PastaDosSubagentes(conversa)
	entradas, err := os.ReadDir(pasta)
	if err != nil {
		return []Subagente{}
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.lido == nil {
		s.lido = map[string]*rastroSub{}
	}
	lista := []Subagente{}
	for _, e := range entradas {
		id, meta := strings.CutSuffix(strings.TrimPrefix(e.Name(), "agent-"), ".meta.json")
		if !meta || !strings.HasPrefix(e.Name(), "agent-") || !idDeSubagente.MatchString(id) {
			continue
		}
		if sub, ok := s.ler(pasta, id, desde); ok {
			lista = append(lista, sub)
		}
	}
	slices.SortStableFunc(lista, func(a, b Subagente) int {
		if ra, rb := a.Estado == SubagenteRodando, b.Estado == SubagenteRodando; ra != rb {
			if ra {
				return -1
			}
			return 1
		}
		return b.Inicio.Compare(a.Inicio)
	})
	if len(lista) > MaxSubagentes {
		lista = lista[:MaxSubagentes]
	}
	return lista
}

func (s *Subagentes) ler(pasta, id string, desde time.Time) (Subagente, bool) {
	var meta struct {
		Tipo      string `json:"agentType"`
		Descricao string `json:"description"`
		Terminou  bool   `json:"finished"`
	}
	bruto, err := lerRegular(filepath.Join(pasta, "agent-"+id+".meta.json"), 64<<10)
	if err != nil || json.Unmarshal(bruto, &meta) != nil {
		return Subagente{}, false
	}
	caminho := filepath.Join(pasta, "agent-"+id+".jsonl")
	r := s.lido[caminho]
	if r == nil {
		r = &rastroSub{estado: SubagenteRodando}
	}
	if err := r.avancar(caminho); err != nil {
		delete(s.lido, caminho)
		return Subagente{}, false
	}
	s.lido[caminho] = r
	estado := r.estado
	if estado == SubagenteRodando {
		switch {
		case r.semFim && meta.Terminou:
			estado = SubagenteTerminou
		case desde.IsZero() || r.ultima.Before(desde):
			estado = SubagenteParou
		}
	}
	return Subagente{
		ID: id, Tipo: curto(meta.Tipo), Descricao: curto(meta.Descricao), Estado: estado,
		Inicio: r.inicio, Ultima: r.ultima, Passo: r.passo, Ferramentas: r.ferramentas,
	}, true
}

func (r *rastroSub) avancar(caminho string) error {
	info, err := os.Lstat(caminho)
	if err != nil {
		return err
	}
	if !info.Mode().IsRegular() {
		return os.ErrInvalid
	}
	if info.Size() == r.lido {
		return nil
	}
	if info.Size() < r.lido {
		*r = rastroSub{estado: SubagenteRodando}
	}
	arquivo, err := os.Open(caminho)
	if err != nil {
		return err
	}
	defer arquivo.Close()
	if _, err := arquivo.Seek(r.lido, io.SeekStart); err != nil {
		return err
	}
	leitor := bufio.NewReaderSize(arquivo, 256<<10)
	for {
		linha, err := leitor.ReadBytes('\n')
		if err == io.EOF {
			return nil
		}
		if err != nil {
			return err
		}
		r.lido += int64(len(linha))
		r.daLinha(linha)
	}
}

func (r *rastroSub) daLinha(b []byte) {
	// Só as falas contam: o arquivo também guarda os pedidos à API.
	if !bytes.Contains(b, []byte(`"isSidechain"`)) || !bytes.Contains(b, []byte(`"message"`)) {
		return
	}
	var l struct {
		linhaDoArquivo
		ErroDaAPI bool `json:"isApiErrorMessage"`
		Mensagem  struct {
			Conteudo json.RawMessage `json:"content"`
			Parada   string          `json:"stop_reason"`
		} `json:"message"`
	}
	if json.Unmarshal(b, &l) != nil || (l.Tipo != "user" && l.Tipo != "assistant") {
		return
	}
	if !l.Quando.IsZero() {
		if r.inicio.IsZero() {
			r.inicio = l.Quando
		}
		r.ultima = l.Quando
	}
	r.estado, r.semFim = SubagenteRodando, false
	if l.Tipo == "user" {
		if bytes.Contains(l.Mensagem.Conteudo, []byte(`"[Request interrupted`)) {
			r.estado = SubagenteParou
		}
		return
	}
	chamou := false
	for _, m := range daLinha(b, true) {
		if m.Tipo == "ferramenta" {
			chamou = true
			r.ferramentas++
		} else {
			m.Texto = curto(m.Texto)
		}
		r.passo = &m
	}
	switch {
	case l.ErroDaAPI:
		r.estado = SubagenteErro
	case chamou || l.Mensagem.Parada == "tool_use" || l.Mensagem.Parada == "pause_turn":
	case l.Mensagem.Parada == "":
		r.semFim = true
	default:
		r.estado = SubagenteTerminou
	}
}

// MensagensDoSubagente lê a conversa de um subagente: a primeira fala é o
// pedido que o agente fez a ele.
func MensagensDoSubagente(conversa, id string, maximo int) ([]Mensagem, error) {
	if !idDeSubagente.MatchString(id) {
		return nil, os.ErrNotExist
	}
	caminho := filepath.Join(PastaDosSubagentes(conversa), "agent-"+id+".jsonl")
	info, err := os.Lstat(caminho)
	if err != nil {
		return nil, err
	}
	if !info.Mode().IsRegular() {
		return nil, os.ErrInvalid
	}
	return mensagens(caminho, maximo, true)
}

// lerRegular lê até `limite` bytes de um arquivo comum; um link não é seguido.
func lerRegular(caminho string, limite int64) ([]byte, error) {
	info, err := os.Lstat(caminho)
	if err != nil {
		return nil, err
	}
	if !info.Mode().IsRegular() || info.Size() > limite {
		return nil, os.ErrInvalid
	}
	return os.ReadFile(caminho)
}
