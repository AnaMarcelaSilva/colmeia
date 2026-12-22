package navegador

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"time"
)

// bloqueados: o que uma página publicada não pode pedir. Arquivos do disco e
// a própria máquina (o núcleo, outros serviços) falham; a internet passa,
// para as bibliotecas de CDN que essas páginas costumam usar.
var bloqueados = []any{
	map[string]any{"urlPattern": "file:*"},
	map[string]any{"urlPattern": "*://localhost*"},
	map[string]any{"urlPattern": "*://127.*"},
	map[string]any{"urlPattern": "*://[::1]*"},
	map[string]any{"urlPattern": "*://0.0.0.0*"},
}

// DesenharPagina desenha um HTML inteiro (de quem publicou, não um modelo
// nosso) numa aba nova, na `largura`, e captura do topo até `alturaMax`
// pixels da página, com `escala` pixels de imagem por pixel da página (1 a 2).
// Cortada diz se a página continuava além disso.
func (d *Desenhista) DesenharPagina(ctx context.Context, html string, largura, alturaMax int, escala float64) (img Imagem, cortada bool, err error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.adiarSaida()
	ctx, cancelar := context.WithTimeout(ctx, 40*time.Second)
	defer cancelar()
	if d.proc == nil {
		p, err := d.iniciar()
		if err != nil {
			return Imagem{}, false, err
		}
		d.proc = p
		d.paginas = map[string]*pagina{}
	}
	c := d.proc.conn
	var alvo struct {
		ID string `json:"targetId"`
	}
	if err := c.chamar(ctx, "", "Target.createTarget", map[string]any{"url": "about:blank"}, &alvo); err != nil {
		d.fecharProcesso()
		return Imagem{}, false, err
	}
	// A aba é só desta página: sai junto com o pedido.
	defer func() {
		fim, cancelarFim := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancelarFim()
		c.chamar(fim, "", "Target.closeTarget", map[string]any{"targetId": alvo.ID}, nil)
	}()
	var sessao struct {
		ID string `json:"sessionId"`
	}
	if err := c.chamar(ctx, "", "Target.attachToTarget", map[string]any{"targetId": alvo.ID, "flatten": true}, &sessao); err != nil {
		return Imagem{}, false, err
	}
	s := sessao.ID
	if largura < 320 {
		largura = 320
	}
	escala = min(max(escala, 1), 2)
	if alturaMax < 200 || alturaMax > AlturaMaxima {
		alturaMax = AlturaMaxima
	}
	for _, passo := range []struct {
		metodo string
		params map[string]any
	}{
		{"Fetch.enable", map[string]any{"patterns": bloqueados}},
		{"Page.enable", nil},
		{"Emulation.setDeviceMetricsOverride", map[string]any{"width": largura, "height": 900, "deviceScaleFactor": escala, "mobile": false}},
	} {
		if err := c.chamar(ctx, s, passo.metodo, passo.params, nil); err != nil {
			return Imagem{}, false, err
		}
	}
	var arvore struct {
		Arvore struct {
			Quadro struct {
				ID string `json:"id"`
			} `json:"frame"`
		} `json:"frameTree"`
	}
	if err := c.chamar(ctx, s, "Page.getFrameTree", nil, &arvore); err != nil {
		return Imagem{}, false, err
	}
	if err := c.chamar(ctx, s, "Page.setDocumentContent", map[string]any{"frameId": arvore.Arvore.Quadro.ID, "html": html}, nil); err != nil {
		return Imagem{}, false, err
	}
	// Espera o carregamento (scripts, fontes e imagens), sem passar de uns
	// segundos: uma página que nunca termina é desenhada como estiver.
	espera := `new Promise(ok => {
		const fim = Date.now() + 8000;
		const pronto = () => document.readyState === 'complete' && [...document.images].every(i => i.complete);
		const olhar = () => {
			if (pronto() || Date.now() > fim) {
				(document.fonts ? document.fonts.ready : Promise.resolve())
					.then(() => new Promise(r => setTimeout(r, 400)))
					.then(() => ok(Math.ceil(Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0))));
			} else setTimeout(olhar, 60);
		};
		olhar();
	})`
	var r struct {
		Resultado struct {
			Valor json.Number `json:"value"`
		} `json:"result"`
	}
	if err := c.chamar(ctx, s, "Runtime.evaluate", map[string]any{"expression": espera, "awaitPromise": true, "returnByValue": true}, &r); err != nil {
		return Imagem{}, false, err
	}
	altura, _ := r.Resultado.Valor.Int64()
	if altura < 1 {
		return Imagem{}, false, ErrDesenho{Motivo: "a página saiu vazia"}
	}
	if int(altura) > alturaMax {
		altura, cortada = int64(alturaMax), true
	}
	var cap struct {
		Dados string `json:"data"`
	}
	if err := c.chamar(ctx, s, "Page.captureScreenshot", map[string]any{
		"format": "png", "captureBeyondViewport": true,
		"clip": map[string]any{"x": 0, "y": 0, "width": largura, "height": altura, "scale": 1},
	}, &cap); err != nil {
		return Imagem{}, false, err
	}
	png, err := base64.StdEncoding.DecodeString(cap.Dados)
	if err != nil {
		return Imagem{}, false, errors.New("o navegador devolveu uma imagem inválida")
	}
	return Imagem{PNG: png, Largura: largura, Altura: int(altura)}, cortada, nil
}
