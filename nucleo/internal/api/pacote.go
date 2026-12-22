package api

import (
	"encoding/json"
	"errors"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/pacote"
)

// Levar a Colmeia para outra máquina: o arquivo .colmeia com o que você
// escolhe e, do outro lado, a troca feita ao abrir de novo. Só o token da
// tela chega aqui (as rotas não são de agente).

func (s *Servidor) rotasPacote(mux *http.ServeMux) {
	mux.HandleFunc("GET /v1/pacote/conteudo", s.conteudoParaLevar)
	mux.HandleFunc("POST /v1/pacote/gerar", s.gerarPacote)
	mux.HandleFunc("POST /v1/pacote/ler", s.lerPacote)
	mux.HandleFunc("POST /v1/pacote/trazer", s.trazerPacote)
}

func (s *Servidor) conteudoParaLevar(w http.ResponseWriter, r *http.Request) {
	perfis, err := s.Banco.ParaLevar(r.Context())
	if err != nil {
		responderErro(w, err)
		return
	}
	casa, _ := os.UserHomeDir()
	responderJSON(w, map[string]any{"perfis": perfis, "pasta": casa, "chaveiro": s.Chaveiro != nil && s.Chaveiro.Disponivel()})
}

func erroDePacote(w http.ResponseWriter, status int, err error) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	json.NewEncoder(w).Encode(map[string]string{"erro": err.Error()})
}

func (s *Servidor) gerarPacote(w http.ResponseWriter, r *http.Request) {
	var o pacote.Opcoes
	if err := ler(r, &o); err != nil {
		responderErro(w, err)
		return
	}
	lerSegredo := func(conta string) (string, error) {
		if s.Chaveiro == nil {
			return "", errors.New("sem chaveiro")
		}
		return s.Chaveiro.Ler(conta)
	}
	m, err := pacote.Gerar(r.Context(), s.Banco, s.DirDados, s.Versao, o, lerSegredo)
	if err != nil {
		erroDePacote(w, http.StatusUnprocessableEntity, err)
		return
	}
	log.Printf("pacote gerado: %d tarefas, %d bytes", m.Tarefas, m.Bytes)
	responderJSON(w, m)
}

type pedidoPacote struct {
	Caminho string           `json:"caminho"`
	Senha   string           `json:"senha"`
	Pastas  map[int64]string `json:"pastas"`
}

func (s *Servidor) lerPacote(w http.ResponseWriter, r *http.Request) {
	var p pedidoPacote
	if err := ler(r, &p); err != nil {
		responderErro(w, err)
		return
	}
	m, err := pacote.LerManifesto(p.Caminho, p.Senha)
	if errors.Is(err, pacote.ErrPedeSenha) {
		responderJSON(w, map[string]any{"pede_senha": true})
		return
	}
	if err != nil {
		erroDePacote(w, http.StatusUnprocessableEntity, err)
		return
	}
	existe := map[int64]bool{}
	for _, pr := range m.Projetos {
		info, err := os.Stat(pr.Caminho)
		existe[pr.ID] = err == nil && info.IsDir()
	}
	tem, err := s.Banco.TemProjetos(r.Context())
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, map[string]any{"manifesto": m, "existe": existe, "nova": !tem})
}

// O tempo para a resposta chegar à tela antes de o núcleo desligar.
const antesDeTrocar = 600 * time.Millisecond

func (s *Servidor) trazerPacote(w http.ResponseWriter, r *http.Request) {
	var p pedidoPacote
	if err := ler(r, &p); err != nil {
		responderErro(w, err)
		return
	}
	if s.AoEncerrar == nil {
		erroDePacote(w, http.StatusNotImplemented, errors.New("este núcleo não pode trazer um pacote"))
		return
	}
	// Por enquanto o pacote entra numa Colmeia nova: o banco dela é trocado.
	if tem, err := s.Banco.TemProjetos(r.Context()); err != nil || tem {
		erroDePacote(w, http.StatusConflict, errors.New("por enquanto, só dá para trazer numa Colmeia sem projetos"))
		return
	}
	for _, pasta := range p.Pastas {
		if pasta != "" && !filepath.IsAbs(pasta) {
			erroDePacote(w, http.StatusUnprocessableEntity, errors.New("a pasta do projeto "+filepath.Base(pasta)+" precisa ser o caminho completo"))
			return
		}
	}
	var guardar pacote.GuardarSegredo
	if s.Chaveiro != nil && s.Chaveiro.Disponivel() {
		guardar = s.Chaveiro.Guardar
	}
	senhas, err := pacote.Preparar(r.Context(), s.DirDados, p.Caminho, p.Senha, p.Pastas, guardar)
	if err != nil {
		erroDePacote(w, http.StatusUnprocessableEntity, err)
		return
	}
	log.Printf("pacote preparado; o núcleo reinicia para aplicar")
	responderJSON(w, map[string]any{"ok": true, "senhas": senhas})
	time.AfterFunc(antesDeTrocar, s.AoEncerrar)
}
