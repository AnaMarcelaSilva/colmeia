package diagrama

import (
	"bytes"
	"context"
	"image/png"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
)

func TestNormalizar(t *testing.T) {
	for entrada, quer := range map[string]string{"mermaid": Mermaid, ".mmd": Mermaid, "PUML": PlantUML, "plantuml": PlantUML, "drawio": Drawio, ".dio": Drawio, "go": ""} {
		if got := Normalizar(entrada); got != quer {
			t.Errorf("%q: %q, queria %q", entrada, got, quer)
		}
	}
}

func TestSkinDoPlantUML(t *testing.T) {
	s := comSkin("@startuml\nA -> B\n@enduml", "claro")
	if !strings.HasPrefix(s, "@startuml\nskinparam backgroundColor transparent") || !strings.HasSuffix(s, "A -> B\n@enduml") {
		t.Errorf("skin no lugar errado:\n%s", s)
	}
	if s := comSkin("A -> B", "escuro"); !strings.HasPrefix(s, "@startuml\n") || !strings.HasSuffix(s, "@enduml\n") {
		t.Errorf("sem @start não embrulhou:\n%s", s)
	}
}

// Com um Chrome na máquina: desenha um mermaid e um draw.io de verdade.
// COLMEIA_SALVAR_DESENHO=<pasta> guarda os PNGs para olhar.
func TestDesenhoDeVerdade(t *testing.T) {
	// Como em navegador_test: o Chrome de verdade só com COLMEIA_TESTE_NAVEGADOR=1
	// (no CI do Linux ele não sobe com a sandbox).
	if testing.Short() || os.Getenv("COLMEIA_TESTE_NAVEGADOR") != "1" {
		t.Skip("defina COLMEIA_TESTE_NAVEGADOR=1 para desenhar num Chrome de verdade")
	}
	if _, _, err := navegador.Encontrar(); err != nil {
		t.Skip("sem Chrome")
	}
	d := &Desenho{Desenhista: &navegador.Desenhista{Dir: filepath.Join(t.TempDir(), "perfil")}}
	t.Cleanup(d.Desenhista.Fechar)
	ctx := context.Background()
	casos := []Pedido{
		{Lingua: "mermaid", Tema: "escuro", Largura: 760, Texto: "flowchart LR\n  A[Cliente digita] --> B[Carrinho pede]\n  B --> C{Vale?}\n  C -- sim --> D[Total com desconto]\n  C -- não --> E[Mostra o motivo]\n  subgraph Loja\n    B\n    C\n  end"},
		{Lingua: "mermaid", Tema: "claro", Largura: 760, Texto: "sequenceDiagram\n  participant T as Tela\n  participant A as API\n  participant B as Banco\n  T->>A: POST /cupons\n  A->>B: busca o cupom\n  B-->>A: cupom\n  A-->>T: total com desconto"},
		{Lingua: "mermaid", Tema: "escuro", Largura: 760, Texto: "erDiagram\n  CARRINHO ||--o{ ITEM : tem\n  CARRINHO }o--|| CUPOM : usa\n  CUPOM {\n    string codigo\n    decimal percentual\n  }"},
		{Lingua: "drawio", Tema: "escuro", Largura: 760, Texto: `<mxfile><diagram id="a" name="P"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="2" value="Loja" style="rounded=1;whiteSpace=wrap;" vertex="1" parent="1"><mxGeometry x="20" y="20" width="120" height="50" as="geometry"/></mxCell><mxCell id="3" value="API" style="rounded=1;whiteSpace=wrap;" vertex="1" parent="1"><mxGeometry x="220" y="20" width="120" height="50" as="geometry"/></mxCell><mxCell id="4" edge="1" parent="1" source="2" target="3"><mxGeometry relative="1" as="geometry"/></mxCell></root></mxGraphModel></diagram></mxfile>`},
	}
	for i, p := range casos {
		img, err := d.Desenhar(ctx, p)
		if err != nil {
			t.Fatalf("%d (%s): %v", i, p.Lingua, err)
		}
		cfg, err := png.DecodeConfig(bytes.NewReader(img.PNG))
		if err != nil || cfg.Width < 100 || img.Largura*2 != cfg.Width {
			t.Fatalf("%d: png %+v, %v (largura %d)", i, cfg, err, img.Largura)
		}
		if dir := os.Getenv("COLMEIA_SALVAR_DESENHO"); dir != "" {
			os.WriteFile(filepath.Join(dir, p.Lingua+"-"+p.Tema+"-"+string(rune('a'+i))+".png"), img.PNG, 0o644)
		}
	}
	// Erro de sintaxe volta como erro do desenho, com a mensagem do mermaid.
	if _, err := d.Desenhar(ctx, Pedido{Lingua: "mermaid", Texto: "flowchart LR\n  A --> ", Largura: 600}); err == nil || !strings.Contains(err.Error(), "mermaid") {
		t.Errorf("erro de sintaxe: %v", err)
	}
}
