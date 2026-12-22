package navegador

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"sync"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/protecao"
)

// Desenhista desenha páginas num Chrome sem janela, só para virar imagem:
// os diagramas (mermaid, draw.io, PlantUML) e as páginas HTML que os agentes
// publicam. É um processo à parte do navegador das tarefas, com perfil
// próprio, que sobe no primeiro pedido e sai depois de um tempo parado.
//
// Cada tipo de página (um modelo com a biblioteca dele) fica aberto numa aba
// e é reaproveitado: o pedido seguinte só chama a função de desenhar.
type Desenhista struct {
	// Dir é a pasta de perfil (0700).
	Dir string
	// Parado: quanto tempo sem pedido até o Chrome sair (padrão 3 min).
	Parado time.Duration

	mu      sync.Mutex
	proc    *processo
	paginas map[string]*pagina
	relogio *time.Timer
}

type pagina struct {
	alvo, sessao string
	largura      int
}

// Recorte é o que o script de desenhar devolve: a região a capturar (em
// pixels da página) ou o erro de quem desenhou.
type Recorte struct {
	X, Y, Largura, Altura float64
	Erro                  string
}

// Imagem desenhada: o PNG (em dobro, para telas densas) e o tamanho em
// pixels da página.
type Imagem struct {
	PNG             []byte
	Largura, Altura int
}

// ErrDesenho é o erro de quem desenhou (o diagrama com erro de sintaxe, por exemplo).
type ErrDesenho struct{ Motivo string }

func (e ErrDesenho) Error() string { return e.Motivo }

// ErrPaginaGrande: a página passou do tamanho que dá para capturar.
var ErrPaginaGrande = errors.New("a página é grande demais para virar imagem")

// AlturaMaxima da captura, em pixels da página.
const AlturaMaxima = 16000

// Desenhar abre (ou reaproveita) a aba do `tipo` com o HTML `modelo`,
// espera window.__pronta, roda `script` (uma expressão que devolve uma
// Promise com o Recorte) numa página de `largura` pixels e captura o recorte.
func (d *Desenhista) Desenhar(ctx context.Context, tipo, modelo, script string, largura int) (Imagem, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.adiarSaida()
	ctx, cancelar := context.WithTimeout(ctx, 30*time.Second)
	defer cancelar()
	if d.proc == nil {
		p, err := d.iniciar()
		if err != nil {
			return Imagem{}, err
		}
		d.proc = p
		d.paginas = map[string]*pagina{}
	}
	pg, err := d.paginaDo(ctx, tipo, modelo)
	if err != nil {
		// O Chrome pode ter saído: na próxima vez começa de novo.
		d.fecharProcesso()
		return Imagem{}, err
	}
	if largura < 200 {
		largura = 200
	}
	if pg.largura != largura {
		if err := d.proc.conn.chamar(ctx, pg.sessao, "Emulation.setDeviceMetricsOverride", map[string]any{
			"width": largura, "height": 800, "deviceScaleFactor": 2, "mobile": false,
		}, nil); err != nil {
			return Imagem{}, err
		}
		pg.largura = largura
	}
	var r struct {
		Resultado struct {
			Valor json.RawMessage `json:"value"`
		} `json:"result"`
		Excecao *struct {
			Texto string `json:"text"`
		} `json:"exceptionDetails"`
	}
	if err := d.proc.conn.chamar(ctx, pg.sessao, "Runtime.evaluate", map[string]any{
		"expression": script, "awaitPromise": true, "returnByValue": true,
	}, &r); err != nil {
		return Imagem{}, err
	}
	if r.Excecao != nil {
		return Imagem{}, ErrDesenho{Motivo: "o desenho falhou: " + r.Excecao.Texto}
	}
	var rec Recorte
	if err := json.Unmarshal(r.Resultado.Valor, &rec); err != nil {
		return Imagem{}, fmt.Errorf("o desenho devolveu algo que não é um recorte: %w", err)
	}
	if rec.Erro != "" {
		return Imagem{}, ErrDesenho{Motivo: rec.Erro}
	}
	if rec.Largura < 1 || rec.Altura < 1 {
		return Imagem{}, ErrDesenho{Motivo: "o desenho saiu vazio"}
	}
	if rec.Altura > AlturaMaxima {
		return Imagem{}, ErrPaginaGrande
	}
	var cap struct {
		Dados string `json:"data"`
	}
	if err := d.proc.conn.chamar(ctx, pg.sessao, "Page.captureScreenshot", map[string]any{
		"format": "png", "captureBeyondViewport": true,
		"clip": map[string]any{"x": rec.X, "y": rec.Y, "width": rec.Largura, "height": rec.Altura, "scale": 1},
	}, &cap); err != nil {
		return Imagem{}, err
	}
	png, err := base64.StdEncoding.DecodeString(cap.Dados)
	if err != nil {
		return Imagem{}, errors.New("o navegador devolveu uma imagem inválida")
	}
	return Imagem{PNG: png, Largura: int(rec.Largura + 0.5), Altura: int(rec.Altura + 0.5)}, nil
}

// paginaDo devolve a aba do tipo, criando com o modelo e esperando ficar pronta.
func (d *Desenhista) paginaDo(ctx context.Context, tipo, modelo string) (*pagina, error) {
	if pg := d.paginas[tipo]; pg != nil {
		return pg, nil
	}
	c := d.proc.conn
	var alvo struct {
		ID string `json:"targetId"`
	}
	if err := c.chamar(ctx, "", "Target.createTarget", map[string]any{"url": "about:blank"}, &alvo); err != nil {
		return nil, err
	}
	var sessao struct {
		ID string `json:"sessionId"`
	}
	if err := c.chamar(ctx, "", "Target.attachToTarget", map[string]any{"targetId": alvo.ID, "flatten": true}, &sessao); err != nil {
		return nil, err
	}
	pg := &pagina{alvo: alvo.ID, sessao: sessao.ID}
	// Nada de arquivos do disco: todo file:// que a página pedir falha.
	if err := c.chamar(ctx, sessao.ID, "Fetch.enable", map[string]any{"patterns": []any{map[string]any{"urlPattern": "file:*"}}}, nil); err != nil {
		return nil, err
	}
	if err := c.chamar(ctx, sessao.ID, "Page.enable", nil, nil); err != nil {
		return nil, err
	}
	if err := c.chamar(ctx, sessao.ID, "Emulation.setDeviceMetricsOverride", map[string]any{"width": 800, "height": 800, "deviceScaleFactor": 2, "mobile": false}, nil); err != nil {
		return nil, err
	}
	pg.largura = 800
	// Fundo transparente: os cantos arredondados do cartão não saem brancos.
	if err := c.chamar(ctx, sessao.ID, "Emulation.setDefaultBackgroundColorOverride", map[string]any{"color": map[string]any{"r": 0, "g": 0, "b": 0, "a": 0}}, nil); err != nil {
		return nil, err
	}
	var arvore struct {
		Arvore struct {
			Quadro struct {
				ID string `json:"id"`
			} `json:"frame"`
		} `json:"frameTree"`
	}
	if err := c.chamar(ctx, sessao.ID, "Page.getFrameTree", nil, &arvore); err != nil {
		return nil, err
	}
	if err := c.chamar(ctx, sessao.ID, "Page.setDocumentContent", map[string]any{"frameId": arvore.Arvore.Quadro.ID, "html": modelo}, nil); err != nil {
		return nil, err
	}
	// O modelo avisa com window.__pronta; enquanto isso, olha de pouco em pouco.
	for {
		var r struct {
			Resultado struct {
				Valor bool `json:"value"`
			} `json:"result"`
		}
		if err := c.chamar(ctx, sessao.ID, "Runtime.evaluate", map[string]any{"expression": "window.__pronta === true", "returnByValue": true}, &r); err != nil {
			return nil, err
		}
		if r.Resultado.Valor {
			break
		}
		select {
		case <-ctx.Done():
			return nil, errors.New("a página de desenho não ficou pronta a tempo")
		case <-time.After(40 * time.Millisecond):
		}
	}
	d.paginas[tipo] = pg
	return pg, nil
}

// adiarSaida reinicia o relógio: sem pedidos por Parado, o Chrome sai.
func (d *Desenhista) adiarSaida() {
	parado := d.Parado
	if parado == 0 {
		parado = 3 * time.Minute
	}
	if d.relogio != nil {
		d.relogio.Stop()
	}
	d.relogio = time.AfterFunc(parado, func() {
		d.mu.Lock()
		defer d.mu.Unlock()
		d.fecharProcesso()
	})
}

func (d *Desenhista) fecharProcesso() {
	if d.proc != nil {
		d.proc.encerrar()
		d.proc = nil
	}
	d.paginas = nil
}

// Fechar encerra o Chrome do desenho, se estiver aberto.
func (d *Desenhista) Fechar() {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.relogio != nil {
		d.relogio.Stop()
	}
	d.fecharProcesso()
}

func (d *Desenhista) iniciar() (*processo, error) {
	executavel, _, err := Encontrar()
	if err != nil {
		return nil, err
	}
	if err := os.MkdirAll(d.Dir, 0o700); err != nil {
		return nil, err
	}
	if err := protecao.Diretorio(d.Dir); err != nil {
		return nil, err
	}
	args := []string{"--headless=new", "--remote-debugging-pipe", "--user-data-dir=" + d.Dir, "--no-first-run", "--no-default-browser-check",
		"--disable-features=Translate", "--password-store=basic", "--hide-scrollbars", "--mute-audio", "--disable-extensions"}
	aberto, err := abrirChrome(executavel, args)
	if err != nil {
		return nil, fmt.Errorf("abrindo o navegador do desenho: %w", err)
	}
	p := &processo{conn: novaConexao(aberto.le, aberto.escreve), matar: aberto.matar, janelas: map[int64]*janela{}, preparando: map[string]*janela{}, fim: make(chan struct{})}
	// Os file:// que a página pedir falham na hora (veja paginaDo).
	p.conn.mu.Lock()
	defer p.conn.mu.Unlock()
	p.conn.aoEvento = func(sessao, metodo string, params json.RawMessage) {
		if metodo != "Fetch.requestPaused" {
			return
		}
		var pedido struct {
			ID string `json:"requestId"`
		}
		if json.Unmarshal(params, &pedido) == nil {
			go func() {
				ctx, cancelar := context.WithTimeout(context.Background(), 5*time.Second)
				defer cancelar()
				p.conn.chamar(ctx, sessao, "Fetch.failRequest", map[string]any{"requestId": pedido.ID, "errorReason": "AccessDenied"}, nil)
			}()
		}
	}
	go func() {
		aberto.esperar()
		aberto.escreve.Close()
		aberto.le.Close()
		p.conn.fechar(errFechado)
		close(p.fim)
	}()
	return p, nil
}
