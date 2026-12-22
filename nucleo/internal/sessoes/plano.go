package sessoes

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"
	"unicode/utf8"
)

// MaxPlano é quanto do plano vai para a tela.
const MaxPlano = 256 << 10

// O nome do arquivo do plano que o Claude Code abre ao lado da conversa
// (/plan). Fica numa pasta temporária da sessão.
const nomeDoPlano = "plan-for-review"

// Plano é o último plano que o agente escreveu na conversa, em markdown.
type Plano struct {
	Texto    string
	Alterado time.Time
	Cortado  bool
	// Vez conta quantas vezes a conversa apresentou um plano (um arquivo novo
	// ou o pedido de aprovação): quando anda, a tela abre o plano.
	Vez int
}

// Planos acha o plano de cada conversa pelo arquivo que o Claude Code guarda
// dela: a chamada que escreveu o plano diz onde ele está. As conversas passam
// de dezenas de MB, então cada leitura continua de onde a anterior parou.
type Planos struct {
	mu        sync.Mutex
	conversas map[string]*rastro
}

// rastro é o que se sabe do plano de uma conversa até `lido` bytes dela.
type rastro struct {
	lido    int64
	arquivo string
	// texto é o plano remontado pela conversa: vale quando o arquivo não
	// existe mais (a pasta temporária some ao reiniciar o computador).
	texto  string
	quando time.Time
	vez    int
}

// Ler devolve o plano da conversa em `caminho`; false quando ela não tem um.
func (p *Planos) Ler(configuracao, caminho string) (Plano, bool) {
	p.mu.Lock()
	defer p.mu.Unlock()
	r := p.conversas[caminho]
	if r == nil {
		r = &rastro{}
	}
	if err := r.avancar(configuracao, caminho); err != nil {
		delete(p.conversas, caminho)
		return Plano{}, false
	}
	if p.conversas == nil {
		p.conversas = map[string]*rastro{}
	}
	p.conversas[caminho] = r
	plano := Plano{Texto: r.texto, Alterado: r.quando}
	if texto, alterado, err := lerPlano(r.arquivo); err == nil {
		plano = Plano{Texto: texto, Alterado: alterado}
	}
	if strings.TrimSpace(plano.Texto) == "" {
		return Plano{}, false
	}
	plano.Texto, plano.Cortado = cortarPlano(plano.Texto)
	plano.Vez = r.vez
	return plano, true
}

// avancar lê as linhas novas da conversa. Uma linha ainda sem o fim fica
// para a próxima vez.
func (r *rastro) avancar(configuracao, caminho string) error {
	arquivo, err := os.Open(caminho)
	if err != nil {
		return err
	}
	defer arquivo.Close()
	info, err := arquivo.Stat()
	if err != nil {
		return err
	}
	if info.Size() < r.lido {
		// O arquivo foi trocado por outro menor: começa de novo.
		*r = rastro{}
	}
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
		r.daLinha(configuracao, linha)
	}
}

func (r *rastro) daLinha(configuracao string, b []byte) {
	// Quase nenhuma linha fala de plano: só essas passam pelo JSON.
	if !bytes.Contains(b, []byte(`"tool_use"`)) ||
		!(bytes.Contains(b, []byte(nomeDoPlano)) || bytes.Contains(b, []byte("ExitPlanMode")) || bytes.Contains(b, []byte("plans"))) {
		return
	}
	var l linhaDoArquivo
	var partes []parteDoConteudo
	if json.Unmarshal(b, &l) != nil || l.Tipo != "assistant" || l.Paralela || json.Unmarshal(l.Mensagem.Conteudo, &partes) != nil {
		return
	}
	for _, p := range partes {
		if p.Tipo != "tool_use" {
			continue
		}
		var e struct {
			Arquivo  string `json:"file_path"`
			Conteudo string `json:"content"`
			Antes    string `json:"old_string"`
			Depois   string `json:"new_string"`
			Todos    bool   `json:"replace_all"`
			Plano    string `json:"plan"`
		}
		if json.Unmarshal(p.Entrada, &e) != nil {
			continue
		}
		switch p.Nome {
		case "Write", "Edit":
			if !arquivoDePlano(configuracao, e.Arquivo) {
				continue
			}
			if e.Arquivo != r.arquivo {
				r.arquivo, r.texto = e.Arquivo, ""
				r.vez++
			}
			switch {
			case p.Nome == "Write":
				r.texto = e.Conteudo
			case e.Antes != "" && e.Todos:
				r.texto = strings.ReplaceAll(r.texto, e.Antes, e.Depois)
			case e.Antes != "":
				r.texto = strings.Replace(r.texto, e.Antes, e.Depois, 1)
			}
			r.quando = l.Quando
		case "ExitPlanMode":
			// O modo de planejamento: o plano pode vir na própria chamada.
			r.vez++
			if strings.TrimSpace(e.Plano) == "" {
				continue
			}
			if !naPastaDosPlanos(configuracao, r.arquivo) {
				r.arquivo = ""
			}
			r.texto, r.quando = e.Plano, l.Quando
		}
	}
}

// arquivoDePlano confere o caminho que veio da conversa: o núcleo só abre os
// arquivos de plano do Claude Code, nunca um caminho qualquer.
func arquivoDePlano(configuracao, caminho string) bool {
	if !filepath.IsAbs(caminho) || filepath.Clean(caminho) != caminho || filepath.Ext(caminho) != ".md" {
		return false
	}
	return strings.HasPrefix(filepath.Base(caminho), nomeDoPlano) || naPastaDosPlanos(configuracao, caminho)
}

func naPastaDosPlanos(configuracao, caminho string) bool {
	return caminho != "" && filepath.Dir(caminho) == filepath.Join(configuracao, "plans")
}

// lerPlano lê o arquivo como está agora (um byte além do limite, para saber
// se foi cortado). Um link não é seguido.
func lerPlano(caminho string) (string, time.Time, error) {
	info, err := os.Lstat(caminho)
	if err != nil {
		return "", time.Time{}, err
	}
	if !info.Mode().IsRegular() {
		return "", time.Time{}, os.ErrInvalid
	}
	arquivo, err := os.Open(caminho)
	if err != nil {
		return "", time.Time{}, err
	}
	defer arquivo.Close()
	bruto, err := io.ReadAll(io.LimitReader(arquivo, MaxPlano+1))
	return string(bruto), info.ModTime(), err
}

// cortarPlano limita o tamanho sem partir uma letra ao meio.
func cortarPlano(texto string) (string, bool) {
	cortado := len(texto) > MaxPlano
	if cortado {
		fim := MaxPlano
		for fim > 0 && !utf8.RuneStart(texto[fim]) {
			fim--
		}
		texto = texto[:fim]
	}
	return strings.ToValidUTF8(texto, "\uFFFD"), cortado
}
