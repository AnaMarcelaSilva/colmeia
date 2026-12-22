package api

import (
	"context"
	"fmt"
	"net/http"
	"regexp"
	"strconv"
	"time"

	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/dados"
	"github.com/AnaMarcelaSilva/colmeia/nucleo/internal/linha"
)

const (
	limitePadraoLinha = 200
	limiteMaximoLinha = 500
)

var padraoData = regexp.MustCompile(`^\d{4}-\d{2}-\d{2}$`)

func (s *Servidor) rotasLinha(mux *http.ServeMux) {
	mux.HandleFunc("GET /v1/perfis/{id}/linha-do-tempo", s.linhaDoTempo)
	mux.HandleFunc("GET /v1/perfis/{id}/resumo", s.resumo)
	mux.HandleFunc("GET /v1/perfis/{id}/apresentacao", s.apresentacao)
}

// data lê AAAA-MM-DD no fuso local.
func data(campo, valor string) (time.Time, error) {
	if !padraoData.MatchString(valor) {
		return time.Time{}, dados.ErrInvalido{Motivo: campo + " precisa estar no formato AAAA-MM-DD."}
	}
	t, err := time.ParseInLocation("2006-01-02", valor, time.Local)
	if err != nil {
		return time.Time{}, dados.ErrInvalido{Motivo: campo + " não é uma data válida."}
	}
	return t, nil
}

// periodo lê de/ate (opcionais) e confere a ordem e o tamanho. A tela não
// lida com fuso: "ultimos=7" (os últimos 7 dias, com hoje) e "mes=atual"
// (do dia 1 até hoje) são calculados aqui.
func periodo(r *http.Request, obrigatorio bool) (de, ate time.Time, err error) {
	q := r.URL.Query()
	agora := time.Now()
	hoje := time.Date(agora.Year(), agora.Month(), agora.Day(), 0, 0, 0, 0, time.Local)
	if v := q.Get("ultimos"); v != "" {
		dias, erro := strconv.Atoi(v)
		if erro != nil || dias < 1 || dias > linha.MaxDiasSprint {
			err = dados.ErrInvalido{Motivo: "O período pode ter de 1 a " + strconv.Itoa(linha.MaxDiasSprint) + " dias."}
			return
		}
		return hoje.AddDate(0, 0, 1-dias), hoje, nil
	}
	if v := q.Get("mes"); v != "" {
		if v != "atual" {
			err = dados.ErrInvalido{Motivo: "mes precisa ser \"atual\"."}
			return
		}
		return time.Date(hoje.Year(), hoje.Month(), 1, 0, 0, 0, 0, time.Local), hoje, nil
	}
	if q.Get("de") == "" && q.Get("ate") == "" && !obrigatorio {
		return
	}
	if de, err = data("A data inicial", q.Get("de")); err != nil {
		return
	}
	if ate, err = data("A data final", q.Get("ate")); err != nil {
		return
	}
	if ate.Before(de) {
		err = dados.ErrInvalido{Motivo: "A data final vem antes da inicial."}
		return
	}
	if ate.Sub(de) > (linha.MaxDiasSprint-1)*24*time.Hour+time.Hour {
		err = dados.ErrInvalido{Motivo: "O período pode ter no máximo " + strconv.Itoa(linha.MaxDiasSprint) + " dias."}
	}
	return
}

// recorte é de onde a linha do tempo, a daily, a sprint e a apresentação
// olham: o perfil inteiro (os dois zerados), um workspace ou um projeto.
type recorte struct {
	Projeto, Workspace int64
	// Tarefa (só na linha do tempo): a aba Linha do tempo da tarefa. O
	// contexto é o do projeto dela; os eventos, só os dela.
	Tarefa int64
}

// recorteDoPedido lê projeto= ou workspace= (nunca os dois).
func recorteDoPedido(r *http.Request) (recorte, error) {
	q := r.URL.Query()
	ler := func(campo string) (int64, error) {
		v := q.Get(campo)
		if v == "" {
			return 0, nil
		}
		id, err := strconv.ParseInt(v, 10, 64)
		if err != nil || id <= 0 {
			return 0, dados.ErrInvalido{Motivo: campo + " inválido"}
		}
		return id, nil
	}
	var rc recorte
	var err error
	if rc.Projeto, err = ler("projeto"); err != nil {
		return rc, err
	}
	if rc.Workspace, err = ler("workspace"); err != nil {
		return rc, err
	}
	if rc.Projeto != 0 && rc.Workspace != 0 {
		return rc, dados.ErrInvalido{Motivo: "Use projeto ou workspace, não os dois."}
	}
	return rc, nil
}

func (rc recorte) filtro(perfil int64) dados.FiltroEventos {
	// Os eventos de uma tarefa são dela: o projeto fica só para o contexto,
	// porque uma tarefa transferida tem história no projeto de antes.
	projeto := rc.Projeto
	if rc.Tarefa != 0 {
		projeto = 0
	}
	return dados.FiltroEventos{Perfil: perfil, Projeto: projeto, Workspace: rc.Workspace, Tarefa: rc.Tarefa}
}

func (rc recorte) desde(perfil int64, desde string) dados.FiltroEventos {
	f := rc.filtro(perfil)
	f.Desde = desde
	return f
}

func (rc recorte) ate(perfil int64, ate string) dados.FiltroEventos {
	f := rc.filtro(perfil)
	f.Ate = ate
	return f
}

// contextoDaLinha junta o que a linha do tempo precisa saber do estado atual
// do perfil (ou de um workspace ou projeto dele). Um projeto ou workspace
// que não é do perfil é "não encontrado". As consultas são as mesmas em
// qualquer recorte: nada é lido projeto por projeto.
func (s *Servidor) contextoDaLinha(ctx context.Context, perfil dados.Perfil, rc recorte) (linha.Contexto, error) {
	c := linha.Contexto{Agora: time.Now(), Fuso: time.Local, Projetos: map[int64]string{}, Tarefas: map[int64]linha.TarefaAtual{}, Ativos: map[int64]linha.Ativo{},
		Workspaces: map[int64]string{}, Ordem: map[int64]int{}, MostrarTempo: perfil.TempoAgentes}
	// A última daily apresentada, se foi dentro da janela da daily: a
	// próxima daily começa dela.
	if desde, err := s.Banco.UltimaDailyApresentada(ctx, perfil.ID); err == nil && !desde.IsZero() && time.Since(desde) < time.Duration(linha.JanelaDaily)*24*time.Hour {
		c.DesdeDaily = desde
	}
	projetos, err := s.Banco.ListarProjetos(ctx, perfil.ID)
	if err != nil {
		return c, err
	}
	noRecorte := map[int64]bool{}
	workspaces := map[int64]bool{}
	nomeWorkspace := ""
	for i, p := range projetos {
		c.Projetos[p.ID] = p.Nome
		c.Workspaces[p.ID] = p.Workspace
		// A mesma ordem da barra lateral: workspace e nome.
		c.Ordem[p.ID] = i
		if (rc.Projeto == 0 || p.ID == rc.Projeto) && (rc.Workspace == 0 || p.WorkspaceID == rc.Workspace) {
			noRecorte[p.ID] = true
			workspaces[p.WorkspaceID] = true
			c.NomesNoEscopo = append(c.NomesNoEscopo, p.Nome)
			nomeWorkspace = p.Workspace
		}
	}
	if (rc.Projeto != 0 || rc.Workspace != 0) && len(noRecorte) == 0 {
		return c, dados.ErrNaoEncontrado
	}
	c.VariosProjetos = len(noRecorte) > 1
	c.VariosWorkspaces = len(workspaces) > 1
	quantos := fmt.Sprintf("%d projetos", len(noRecorte))
	switch {
	case rc.Projeto != 0:
		c.Escopo = c.NomesNoEscopo[0]
	case rc.Workspace != 0 && len(noRecorte) == 1:
		c.Escopo = nomeWorkspace + " · " + c.NomesNoEscopo[0]
	case rc.Workspace != 0:
		c.Escopo = nomeWorkspace + " · " + quantos
	case len(noRecorte) > 1:
		c.Escopo = "todos os projetos · " + quantos
	}
	tarefas, err := s.Banco.ListarTarefasDoPerfil(ctx, perfil.ID)
	if err != nil {
		return c, err
	}
	for _, t := range tarefas {
		if noRecorte[t.ProjetoID] || (rc.Projeto == 0 && rc.Workspace == 0) {
			c.Tarefas[t.ID] = linha.TarefaAtual{ID: t.ID, Titulo: t.Titulo, Coluna: t.Coluna, ProjetoID: t.ProjetoID, Conversa: t.Conversa()}
		}
	}
	for _, sessao := range s.Agentes.Sessoes() {
		if !sessao.Encerrada() {
			estado, _, desde := sessao.Estado()
			ativo := linha.Ativo{Estado: estado, Desde: desde}
			if ctxAgente, ok := s.contexto(sessao.ID); ok {
				ativo.Tarefa = ctxAgente.TarefaID
			}
			c.Ativos[sessao.ID] = ativo
		}
	}
	c.AnexosRemovidos, err = s.Banco.AnexosRemovidos(ctx, perfil.ID)
	if err != nil {
		return c, err
	}
	c.Pedidos, err = s.Banco.TextosDosPedidos(ctx, perfil.ID)
	return c, err
}

// recorteDaTarefa lê tarefa= (opcional, sem projeto= nem workspace=): a
// tarefa precisa ser do perfil, e o recorte vira o projeto dela.
func (s *Servidor) recorteDaTarefa(r *http.Request, perfil int64, rc recorte) (recorte, error) {
	v := r.URL.Query().Get("tarefa")
	if v == "" {
		return rc, nil
	}
	id, err := strconv.ParseInt(v, 10, 64)
	if err != nil || id <= 0 {
		return rc, dados.ErrInvalido{Motivo: "tarefa inválida"}
	}
	if rc.Projeto != 0 || rc.Workspace != 0 {
		return rc, dados.ErrInvalido{Motivo: "Use tarefa sozinha, sem projeto nem workspace."}
	}
	t, _, dono, err := s.Banco.Tarefa(r.Context(), id)
	if err != nil {
		return rc, err
	}
	if dono != perfil {
		return rc, dados.ErrNaoEncontrado
	}
	return recorte{Projeto: t.ProjetoID, Tarefa: id}, nil
}

func inicioDoDia(t time.Time) string { return t.UTC().Format(time.RFC3339Nano) }

// linhaDoTempo devolve os dias do perfil, do mais novo para o mais antigo, em
// páginas de eventos: `antes` é o `proximo` da página anterior.
func (s *Servidor) linhaDoTempo(w http.ResponseWriter, r *http.Request) {
	perfil, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	p, err := s.Banco.Perfil(r.Context(), perfil)
	if err != nil {
		responderErro(w, err)
		return
	}
	rc, err := recorteDoPedido(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	if rc, err = s.recorteDaTarefa(r, p.ID, rc); err != nil {
		responderErro(w, err)
		return
	}
	de, ate, err := periodo(r, false)
	if err != nil {
		responderErro(w, err)
		return
	}
	q := r.URL.Query()
	limite := limitePadraoLinha
	if v := q.Get("limite"); v != "" {
		if limite, err = strconv.Atoi(v); err != nil || limite < 1 || limite > limiteMaximoLinha {
			responderErro(w, dados.ErrInvalido{Motivo: "limite precisa estar entre 1 e 500"})
			return
		}
	}
	var antes int64
	if v := q.Get("antes"); v != "" {
		if antes, err = strconv.ParseInt(v, 10, 64); err != nil || antes <= 0 {
			responderErro(w, dados.ErrInvalido{Motivo: "antes inválido"})
			return
		}
	}
	c, err := s.contextoDaLinha(r.Context(), p, rc)
	if err != nil {
		responderErro(w, err)
		return
	}
	filtro := rc.filtro(perfil)
	filtro.Antes, filtro.Limite = antes, limite
	if !de.IsZero() {
		filtro.Desde, filtro.Ate = inicioDoDia(de), inicioDoDia(ate.AddDate(0, 0, 1))
	}
	eventos, err := s.Banco.ListarEventos(r.Context(), filtro)
	if err != nil {
		responderErro(w, err)
		return
	}
	var proximo int64
	if len(eventos) == limite {
		proximo = eventos[len(eventos)-1].ID
	}
	criado := p.CriadoEm
	if t, err := time.Parse(time.RFC3339Nano, p.CriadoEm); err == nil {
		criado = t.Local().Format("02/01/2006")
	}
	responderJSON(w, map[string]any{"dias": linha.Montar(eventos, c), "proximo": proximo, "perfil_criado_em": criado, "tempo_agentes": c.MostrarTempo})
}

// resumo monta a daily (tipo=daily) ou a sprint (tipo=sprint&de=&ate=), em
// JSON ou, com formato=markdown, pronto para salvar.
func (s *Servidor) resumo(w http.ResponseWriter, r *http.Request) {
	perfil, err := idDaRota(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	p, err := s.Banco.Perfil(r.Context(), perfil)
	if err != nil {
		responderErro(w, err)
		return
	}
	rc, err := recorteDoPedido(r)
	if err != nil {
		responderErro(w, err)
		return
	}
	q := r.URL.Query()
	formato := q.Get("formato")
	if formato != "" && formato != "json" && formato != "markdown" {
		responderErro(w, dados.ErrInvalido{Motivo: "formato precisa ser json ou markdown"})
		return
	}
	c, err := s.contextoDaLinha(r.Context(), p, rc)
	if err != nil {
		responderErro(w, err)
		return
	}
	switch q.Get("tipo") {
	case "daily":
		hoje := time.Now()
		inicio := time.Date(hoje.Year(), hoje.Month(), hoje.Day(), 0, 0, 0, 0, time.Local).AddDate(0, 0, -linha.JanelaDaily)
		eventos, err := s.Banco.ListarEventos(r.Context(), rc.desde(perfil, inicioDoDia(inicio)))
		if err != nil {
			responderErro(w, err)
			return
		}
		if c.ForaDaDaily, err = s.Banco.ForaDaDaily(r.Context(), perfil, hoje.Format("2006-01-02")); err != nil {
			responderErro(w, err)
			return
		}
		d := linha.Daily(eventos, c)
		if formato == "markdown" {
			responderMarkdown(w, d.Texto+"\n")
			return
		}
		responderJSON(w, d)
	case "sprint":
		de, ate, _, err := s.periodoDaSprint(r, &c)
		if err != nil {
			responderErro(w, err)
			return
		}

		// O histórico até o fim do período: o anterior diz onde cada tarefa estava.
		eventos, err := s.Banco.ListarEventos(r.Context(), rc.ate(perfil, inicioDoDia(ate.AddDate(0, 0, 1))))
		if err != nil {
			responderErro(w, err)
			return
		}
		sprint := linha.Sprint(eventos, de, ate, c)
		if formato == "markdown" {
			responderMarkdown(w, sprint.Markdown)
			return
		}
		responderJSON(w, sprint)
	default:
		responderErro(w, dados.ErrInvalido{Motivo: "tipo precisa ser daily ou sprint"})
	}
}

func responderMarkdown(w http.ResponseWriter, texto string) {
	w.Header().Set("Content-Type", "text/markdown; charset=utf-8")
	w.Header().Set("X-Content-Type-Options", "nosniff")
	w.Write([]byte(texto))
}

// apresentacao monta o deck da daily (tipo=daily) ou da sprint
// (tipo=sprint, com o período como no resumo): uma tarefa por slide, com os
// anexos e as notas de cada uma.
func (s *Servidor) apresentacao(w http.ResponseWriter, r *http.Request) {
	tipo := r.URL.Query().Get("tipo")
	if tipo != "daily" && tipo != "sprint" {
		responderErro(w, dados.ErrInvalido{Motivo: "tipo precisa ser daily ou sprint"})
		return
	}
	deck, err := s.montarDeck(r, tipo)
	if err != nil {
		responderErro(w, err)
		return
	}
	responderJSON(w, deck)
}

// montarDeck é o deck do perfil da rota, no recorte e no período do pedido.
func (s *Servidor) montarDeck(r *http.Request, tipo string) (linha.Deck, error) {
	perfil, err := idDaRota(r)
	if err != nil {
		return linha.Deck{}, err
	}
	return s.montarDeckDe(r, perfil, tipo)
}

// montarDeckDe é montarDeck para o perfil dado (a rota pode ser de outra coisa).
func (s *Servidor) montarDeckDe(r *http.Request, perfil int64, tipo string) (linha.Deck, error) {
	p, err := s.Banco.Perfil(r.Context(), perfil)
	if err != nil {
		return linha.Deck{}, err
	}
	rc, err := recorteDoPedido(r)
	if err != nil {
		return linha.Deck{}, err
	}
	c, err := s.contextoDaLinha(r.Context(), p, rc)
	if err != nil {
		return linha.Deck{}, err
	}
	var deck linha.Deck
	if tipo == "daily" {
		hoje := time.Now()
		inicio := time.Date(hoje.Year(), hoje.Month(), hoje.Day(), 0, 0, 0, 0, time.Local).AddDate(0, 0, -linha.JanelaDaily)
		eventos, err := s.Banco.ListarEventos(r.Context(), rc.desde(perfil, inicioDoDia(inicio)))
		if err != nil {
			return linha.Deck{}, err
		}
		if c.ForaDaDaily, err = s.Banco.ForaDaDaily(r.Context(), perfil, hoje.Format("2006-01-02")); err != nil {
			return linha.Deck{}, err
		}
		deck = linha.Apresentacao(eventos, time.Time{}, time.Time{}, c, tipo)
	} else {
		de, ate, sprint, err := s.periodoDaSprintDe(r, perfil, &c)
		if err != nil {
			return linha.Deck{}, err
		}
		eventos, err := s.Banco.ListarEventos(r.Context(), rc.ate(perfil, inicioDoDia(ate.AddDate(0, 0, 1))))
		if err != nil {
			return linha.Deck{}, err
		}
		deck = linha.Apresentacao(eventos, de, ate, c, tipo)
		deck.SprintID = sprint
		deck.Assuntos = c.Assuntos
	}
	ids := deck.Tarefas()
	inicio, _ := time.ParseInLocation("2006-01-02", deck.De, time.Local)
	fim, _ := time.ParseInLocation("2006-01-02", deck.Ate, time.Local)
	anexos, err := s.Banco.AnexosDasTarefas(r.Context(), ids, inicioDoDia(inicio), inicioDoDia(fim.AddDate(0, 0, 1)))
	if err != nil {
		return linha.Deck{}, err
	}
	notas, err := s.Banco.NotasDoPeriodo(r.Context(), ids, tipo, deck.ChaveNota)
	if err != nil {
		return linha.Deck{}, err
	}
	// Sem nota neste período, a última de outro: na sprint, a da sprint
	// anterior; na daily, a frase de ontem.
	anteriores, err := s.Banco.UltimasNotas(r.Context(), ids, tipo)
	if err != nil {
		return linha.Deck{}, err
	}
	deck.Completar(anexos, notas, anteriores)
	if err := s.marcarPaginas(r.Context(), &deck); err != nil {
		return linha.Deck{}, err
	}
	lousas, err := s.Banco.LousasDasTarefas(r.Context(), ids)
	if err != nil {
		return linha.Deck{}, err
	}
	deck.CompletarLousas(lousas)
	montagens, err := s.Banco.MontagensDasTarefas(r.Context(), ids, tipo, deck.ChaveNota)
	if err != nil {
		return linha.Deck{}, err
	}
	// A tarefa que ainda não tem montagem ganha a simples agora.
	for _, sl := range deck.Slides {
		if _, ok := montagens[sl.TarefaID]; ok || sl.Removida {
			continue
		}
		if m, err := s.montagemDaTarefa(r.Context(), sl.TarefaID, alvo{Reuniao: tipo, Periodo: deck.ChaveNota}); err == nil {
			if g, err := guardada(m); err == nil {
				montagens[sl.TarefaID] = g
			}
		}
	}
	deck.CompletarMontagens(montagens)
	// A pauta desta reunião: a ordem e os vistos; na daily, a hora em que
	// a de hoje foi apresentada.
	pauta, err := s.Banco.Pauta(r.Context(), perfil, tipo, deck.ChaveNota)
	if err != nil {
		return linha.Deck{}, err
	}
	fechada := ""
	if tipo == "daily" {
		if em, err := s.Banco.DailyApresentada(r.Context(), perfil, deck.ChaveNota); err == nil && em != "" {
			if t, err := time.Parse(time.RFC3339Nano, em); err == nil {
				fechada = t.In(time.Local).Format("15:04")
			}
		}
	}
	deck.CompletarPauta(pauta, fechada)
	return deck, nil
}
