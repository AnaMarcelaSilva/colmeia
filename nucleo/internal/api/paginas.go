package api

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"unicode/utf8"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/anexos"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/arquivos"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/linha"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/navegador"
)

// MaxPagina: o maior HTML que um agente pode publicar.
const MaxPagina = 5 << 20

// Na daily, a página vai como imagem nesta largura, até esta altura.
const (
	larguraDaily = 1200
	alturaDaily  = 3600
	escalaDaily  = 1.5
	// alturaLeitura: na Colmeia, a página é mostrada até esta altura.
	alturaLeitura = 12000
)

func (s *Servidor) rotasPaginas(mux *http.ServeMux) {
	mux.HandleFunc("POST /v1/agente/paginas", s.doAgente(s.agentePublicarPagina))
	mux.HandleFunc("GET /v1/tarefas/{id}/paginas", s.listarPaginas)
	mux.HandleFunc("GET /v1/paginas/{id}/html", s.htmlDaPagina)
	mux.HandleFunc("GET /v1/paginas/{id}/imagem", s.imagemDaPagina)
	mux.HandleFunc("POST /v1/paginas/{id}/daily", s.paginaParaDaily)
	mux.HandleFunc("DELETE /v1/paginas/{id}/daily", s.tirarPaginaDaDaily)
	mux.HandleFunc("PATCH /v1/paginas/{id}", s.mudarPagina)
	mux.HandleFunc("DELETE /v1/paginas/{id}", s.removerPagina)
}

func (s *Servidor) pastaPaginas(perfil int64) string {
	return filepath.Join(s.DirDados, "paginas", strconv.FormatInt(perfil, 10))
}

func (s *Servidor) arquivoDaPagina(p dados.Pagina) string {
	return filepath.Join(s.pastaPaginas(p.PerfilID), p.Sha256+".html")
}

// cacheDePaginas guarda as últimas imagens desenhadas (sha + largura).
type cacheDePaginas struct {
	mu     sync.Mutex
	ordem  []string
	imagem map[string]imagemDePagina
}

type imagemDePagina struct {
	navegador.Imagem
	cortada bool
}

func (c *cacheDePaginas) pegar(k string) (imagemDePagina, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	i, ok := c.imagem[k]
	return i, ok
}

func (c *cacheDePaginas) por(k string, i imagemDePagina) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.imagem == nil {
		c.imagem = map[string]imagemDePagina{}
	}
	if _, ok := c.imagem[k]; !ok {
		c.ordem = append(c.ordem, k)
	}
	c.imagem[k] = i
	for len(c.ordem) > 12 {
		delete(c.imagem, c.ordem[0])
		c.ordem = c.ordem[1:]
	}
}

// agentePublicarPagina: o agente publica um HTML (o texto ou um arquivo da
// pasta da tarefa) com um título. Fica guardado fora do repositório.
func (s *Servidor) agentePublicarPagina(w http.ResponseWriter, r *http.Request, q quemAgente) {
	var pedido struct {
		Titulo  string `json:"titulo"`
		HTML    string `json:"html"`
		Caminho string `json:"caminho"`
	}
	if err := lerAte(r, &pedido, MaxPagina+(64<<10)); err != nil {
		responderErro(w, err)
		return
	}
	html := []byte(pedido.HTML)
	switch {
	case pedido.HTML != "" && pedido.Caminho != "":
		responderErro(w, dados.ErrInvalido{Motivo: "mande o html ou o caminho, não os dois"})
		return
	case pedido.Caminho != "":
		bruto, err := arquivos.LerInteiro(q.pasta, pedido.Caminho, MaxPagina)
		if err != nil {
			responderErro(w, erroDeArquivo(err))
			return
		}
		html = bruto
	}
	if len(bytes.TrimSpace(html)) == 0 {
		responderErro(w, dados.ErrInvalido{Motivo: "a página está vazia"})
		return
	}
	if len(html) > MaxPagina {
		responderErro(w, dados.ErrInvalido{Motivo: fmt.Sprintf("a página passa de %d MB", MaxPagina>>20)})
		return
	}
	if !utf8.Valid(html) {
		responderErro(w, dados.ErrInvalido{Motivo: "a página não é texto UTF-8"})
		return
	}
	if !strings.Contains(strings.ToLower(string(html[:min(len(html), 4096)])), "<") {
		responderErro(w, dados.ErrInvalido{Motivo: "isso não parece HTML"})
		return
	}
	soma := sha256.Sum256(html)
	sha := hex.EncodeToString(soma[:])
	pasta := s.pastaPaginas(q.perfil)
	if err := os.MkdirAll(pasta, 0o700); err != nil {
		responderErro(w, err)
		return
	}
	destino := filepath.Join(pasta, sha+".html")
	if _, err := os.Stat(destino); err != nil {
		temp := destino + ".tmp"
		if err := os.WriteFile(temp, html, 0o600); err != nil {
			responderErro(w, err)
			return
		}
		if err := os.Rename(temp, destino); err != nil {
			responderErro(w, err)
			return
		}
	}
	p, err := s.Banco.CriarPagina(r.Context(), dados.NovaPagina{Perfil: q.perfil, Tarefa: q.tarefa.ID, Agente: q.ctx.ID, Titulo: pedido.Titulo, Sha256: sha, Bytes: len(html)})
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, p)
}

func (s *Servidor) listarPaginas(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	lista, err := s.Banco.PaginasDaTarefa(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, lista)
}

func (s *Servidor) paginaDaRota(w http.ResponseWriter, r *http.Request) (dados.Pagina, []byte, bool) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return dados.Pagina{}, nil, false
	}
	p, err := s.Banco.Pagina(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return p, nil, false
	}
	html, err := os.ReadFile(s.arquivoDaPagina(p))
	if err != nil {
		responderErro(w, dados.ErrNaoEncontrado)
		return p, nil, false
	}
	return p, html, true
}

// htmlDaPagina devolve o HTML como texto (o app grava num arquivo para
// abrir no navegador; aqui nunca é servido como página).
func (s *Servidor) htmlDaPagina(w http.ResponseWriter, r *http.Request) {
	_, html, ok := s.paginaDaRota(w, r)
	if !ok {
		return
	}
	w.Header().Set("Content-Type", "text/plain; charset=utf-8")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	w.Write(html)
}

// desenharPagina: a imagem da página na largura, do cache se já foi feita.
func (s *Servidor) desenharPagina(r *http.Request, p dados.Pagina, html []byte, largura, altura int, escala float64) (imagemDePagina, error) {
	k := fmt.Sprintf("%s:%d:%d:%.2f", p.Sha256, largura, altura, escala)
	if i, ok := s.paginasDesenhadas.pegar(k); ok {
		return i, nil
	}
	img, cortada, err := s.desenho().Desenhista.DesenharPagina(r.Context(), string(html), largura, altura, escala)
	if err != nil {
		return imagemDePagina{}, err
	}
	i := imagemDePagina{Imagem: img, cortada: cortada}
	s.paginasDesenhadas.por(k, i)
	return i, nil
}

func responderErroDeDesenho(w http.ResponseWriter, err error) {
	var de navegador.ErrDesenho
	switch {
	case errors.As(err, &de):
		responderStatus(w, http.StatusUnprocessableEntity, map[string]any{"erro": de.Motivo})
	case errors.Is(err, navegador.ErrSemNavegador):
		responderStatus(w, http.StatusUnprocessableEntity, map[string]any{"erro": err.Error()})
	default:
		responderStatus(w, http.StatusInternalServerError, map[string]any{"erro": "A página não foi desenhada: " + err.Error()})
	}
}

// imagemDaPagina: o PNG da página na ?largura= pedida e na ?escala= (a da
// tela de quem pede, de 1 a 2), com o tamanho em X-Largura e X-Altura e
// X-Cortada quando a página continua.
func (s *Servidor) imagemDaPagina(w http.ResponseWriter, r *http.Request) {
	p, html, ok := s.paginaDaRota(w, r)
	if !ok {
		return
	}
	largura, _ := strconv.Atoi(r.URL.Query().Get("largura"))
	largura = min(max(largura, 480), 1800)
	escala, err := strconv.ParseFloat(r.URL.Query().Get("escala"), 64)
	if err != nil {
		escala = 2
	}
	escala = min(max(escala, 1), 2)
	i, err := s.desenharPagina(r, p, html, largura, alturaLeitura, escala)
	if err != nil {
		responderErroDeDesenho(w, err)
		return
	}
	w.Header().Set("Content-Type", "image/png")
	w.Header().Set("X-Largura", strconv.Itoa(i.Largura))
	w.Header().Set("X-Altura", strconv.Itoa(i.Altura))
	if i.cortada {
		w.Header().Set("X-Cortada", "1")
	}
	w.Write(i.PNG)
}

// paginaParaDaily: a página vira um anexo-imagem da tarefa (com o título
// de legenda), e assim aparece nos slides da daily e da sprint. Levar de
// novo não duplica: devolve o anexo que já está lá.
func (s *Servidor) paginaParaDaily(w http.ResponseWriter, r *http.Request) {
	p, html, ok := s.paginaDaRota(w, r)
	if !ok {
		return
	}
	if p.AnexoID != 0 {
		if a, err := s.Banco.Anexo(r.Context(), p.AnexoID); err == nil && !a.Removido {
			responderJSON(w, map[string]any{"anexo": a.ID})
			return
		}
	}
	i, err := s.desenharPagina(r, p, html, larguraDaily, alturaDaily, escalaDaily)
	if err != nil {
		responderErroDeDesenho(w, err)
		return
	}
	anexo, err := s.gravarAnexo(r.Context(), i.PNG, "image/png", dados.NovoAnexo{Perfil: p.PerfilID, Tarefa: p.TarefaID, Origem: "arquivo", Legenda: p.Titulo})
	if err != nil {
		responderErro(w, err)
		return
	}
	if err := s.Banco.PaginaNaDaily(r.Context(), p.ID, anexo.ID); err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"anexo": anexo.ID})
}

// marcarPaginas diz, nos anexos do deck, quais são páginas levadas para a
// reunião (o slide mostra como seção com título).
func (s *Servidor) marcarPaginas(ctx context.Context, deck *linha.Deck) error {
	var ids []int64
	for _, sl := range deck.Slides {
		for _, a := range sl.Anexos {
			ids = append(ids, a.ID)
		}
	}
	paginas, err := s.Banco.PaginasDosAnexos(ctx, ids)
	if err != nil {
		return err
	}
	for i := range deck.Slides {
		for k := range deck.Slides[i].Anexos {
			a := &deck.Slides[i].Anexos[k]
			if p, ok := paginas[a.ID]; ok {
				a.Pagina, a.Titulo, a.Fechada = p.ID, p.Titulo, p.Fechada
			}
		}
	}
	return nil
}

// tirarPaginaDaDaily: o anexo da página sai (como pelo × do slide).
func (s *Servidor) tirarPaginaDaDaily(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	p, err := s.Banco.Pagina(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	if p.AnexoID != 0 {
		anexo, emUso, err := s.Banco.RemoverAnexo(r.Context(), p.AnexoID)
		if err != nil && !errors.Is(err, dados.ErrNaoEncontrado) {
			responderErro(w, err)
			return
		}
		if err == nil && !emUso {
			if caminho, err := anexos.Caminho(s.pastaAnexos(anexo.PerfilID), anexo.Sha256, anexo.Formato); err == nil {
				os.Remove(caminho)
			}
		}
	}
	if err := s.Banco.PaginaNaDaily(r.Context(), p.ID, 0); err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{})
}

// mudarPagina: por ora, só se a seção fica fechada no slide.
func (s *Servidor) mudarPagina(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	var pedido struct {
		Fechada *bool `json:"fechada"`
	}
	if err := ler(r, &pedido); err != nil {
		responderErro(w, err)
		return
	}
	if pedido.Fechada != nil {
		if err := s.Banco.FecharPagina(r.Context(), id, *pedido.Fechada); err != nil {
			responderErro(w, err)
			return
		}
	}
	responderJSON(w, map[string]any{})
}

func (s *Servidor) removerPagina(w http.ResponseWriter, r *http.Request) {
	id, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	p, err := s.Banco.Pagina(r.Context(), id)
	if err != nil {
		responderErro(w, err)
		return
	}
	if err := s.Banco.RemoverPagina(r.Context(), p); err != nil {
		responderErro(w, err)
		return
	}
	// O HTML sai do disco quando nenhuma página aponta mais para ele.
	if usado, err := s.Banco.ShaDePaginaEmUso(r.Context(), p.Sha256); err == nil && !usado {
		os.Remove(s.arquivoDaPagina(p))
	}
	responderJSON(w, map[string]any{})
}
