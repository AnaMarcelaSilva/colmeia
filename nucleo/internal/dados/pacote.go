package dados

import (
	"context"
	"database/sql"
	"fmt"
	"strconv"
	"strings"
)

// O que levar para outra Colmeia: a árvore que a tela mostra para escolher
// e o filtro que corta uma cópia do banco ao que foi escolhido.

type TarefaParaLevar struct {
	ID           int64  `json:"id"`
	Titulo       string `json:"titulo"`
	Projeto      string `json:"projeto"`
	Coluna       string `json:"coluna"`
	Tipo         string `json:"tipo"`
	AtualizadaEm string `json:"atualizada_em"`
}

type WorkspaceParaLevar struct {
	ID       int64             `json:"id"`
	Nome     string            `json:"nome"`
	Projetos int               `json:"projetos"`
	Tarefas  []TarefaParaLevar `json:"tarefas"`
}

type PerfilParaLevar struct {
	ID           int64                `json:"id"`
	Nome         string               `json:"nome"`
	Workspaces   []WorkspaceParaLevar `json:"workspaces"`
	Bancos       int                  `json:"bancos"`
	Conhecimento int                  `json:"conhecimento"`
	Rotinas      int                  `json:"rotinas"`
	Comandos     int                  `json:"comandos"`
	ContasIA     int                  `json:"contas_ia"`
}

// ParaLevar monta a árvore perfis > workspaces > tarefas com as contagens.
func (b *Banco) ParaLevar(ctx context.Context) ([]PerfilParaLevar, error) {
	perfis := []PerfilParaLevar{}
	linhas, err := b.db.QueryContext(ctx, `SELECT id, nome FROM perfis ORDER BY id`)
	if err != nil {
		return nil, err
	}
	for linhas.Next() {
		var p PerfilParaLevar
		if err := linhas.Scan(&p.ID, &p.Nome); err != nil {
			linhas.Close()
			return nil, err
		}
		p.Workspaces = []WorkspaceParaLevar{}
		perfis = append(perfis, p)
	}
	linhas.Close()
	for i := range perfis {
		p := &perfis[i]
		contar := func(consulta string) int {
			var n int
			b.db.QueryRowContext(ctx, consulta, p.ID).Scan(&n)
			return n
		}
		p.Bancos = contar(`SELECT COUNT(*) FROM conexoes_banco WHERE perfil_id = ?`)
		p.Conhecimento = contar(`SELECT COUNT(*) FROM conhecimento c LEFT JOIN projetos pr ON pr.id = c.projeto_id
			JOIN workspaces w ON w.id = COALESCE(c.workspace_id, pr.workspace_id) WHERE w.perfil_id = ?`)
		p.Rotinas = contar(`SELECT COUNT(*) FROM rotinas r JOIN workspaces w ON w.id = r.workspace_id WHERE w.perfil_id = ?`)
		p.Comandos = contar(`SELECT COUNT(*) FROM comandos c JOIN projetos pr ON pr.id = c.projeto_id JOIN workspaces w ON w.id = pr.workspace_id WHERE w.perfil_id = ?`)
		p.ContasIA = contar(`SELECT COUNT(*) FROM contas_ia WHERE perfil_id = ? AND modo = 'separada'`)
		ws, err := b.db.QueryContext(ctx, `SELECT w.id, w.nome, (SELECT COUNT(*) FROM projetos WHERE workspace_id = w.id)
			FROM workspaces w WHERE w.perfil_id = ? ORDER BY w.nome`, p.ID)
		if err != nil {
			return nil, err
		}
		for ws.Next() {
			w := WorkspaceParaLevar{Tarefas: []TarefaParaLevar{}}
			if err := ws.Scan(&w.ID, &w.Nome, &w.Projetos); err != nil {
				ws.Close()
				return nil, err
			}
			p.Workspaces = append(p.Workspaces, w)
		}
		ws.Close()
		for j := range p.Workspaces {
			w := &p.Workspaces[j]
			ts, err := b.db.QueryContext(ctx, `SELECT t.id, t.titulo, pr.nome, t.coluna, t.tipo, t.atualizado_em
				FROM tarefas t JOIN projetos pr ON pr.id = t.projeto_id WHERE pr.workspace_id = ?
				ORDER BY t.coluna = 'concluido', t.atualizado_em DESC`, w.ID)
			if err != nil {
				return nil, err
			}
			for ts.Next() {
				var t TarefaParaLevar
				if err := ts.Scan(&t.ID, &t.Titulo, &t.Projeto, &t.Coluna, &t.Tipo, &t.AtualizadaEm); err != nil {
					ts.Close()
					return nil, err
				}
				w.Tarefas = append(w.Tarefas, t)
			}
			ts.Close()
		}
	}
	return perfis, nil
}

// TemProjetos diz se esta Colmeia já tem algum projeto (então não está nova).
func (b *Banco) TemProjetos(ctx context.Context) (bool, error) {
	var n int
	err := b.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM projetos`).Scan(&n)
	return n > 0, err
}

// Filtro diz o que fica na cópia. Workspaces vazios: todos os dos perfis.
// ConcluidasDesde ("AAAA-MM-DD", vazio = todas) corta as concluídas antes da
// data; as abertas vão sempre, a não ser as de Fora.
type Filtro struct {
	Perfis          []int64 `json:"perfis"`
	Workspaces      []int64 `json:"workspaces"`
	ConcluidasDesde string  `json:"concluidas_desde"`
	Fora            []int64 `json:"fora"`
	Bancos          bool    `json:"bancos"`
	Conhecimento    bool    `json:"conhecimento"`
	Rotinas         bool    `json:"rotinas"`
	Comandos        bool    `json:"comandos"`
}

// ArquivoDoPacote: um arquivo da pasta de dados que vai junto.
type AnexoNoPacote struct {
	Perfil  int64
	Sha     string
	Formato string
}

type SessaoNoPacote struct {
	Perfil int64
	ID     string
}

type ProjetoNoPacote struct {
	ID        int64  `json:"id"`
	Nome      string `json:"nome"`
	Caminho   string `json:"caminho"`
	Workspace string `json:"workspace"`
	Perfil    string `json:"perfil"`
}

// Conteudo é o que ficou na cópia depois do filtro: os arquivos e segredos
// que precisam ir junto.
type Conteudo struct {
	Anexos       []AnexoNoPacote
	Paginas      []AnexoNoPacote
	Conhecimento []struct {
		ID   int64
		Nome string
	}
	Segredos []string // chave_segredo das conexões com a senha no chaveiro
	Sessoes  []SessaoNoPacote
	Projetos []ProjetoNoPacote
	Perfis   []int64
	Contas   []struct {
		Perfil     int64
		Ferramenta string
	}
	Tarefas int
}

func lista(ids []int64) string {
	if len(ids) == 0 {
		return "0"
	}
	partes := make([]string, len(ids))
	for i, id := range ids {
		partes[i] = strconv.FormatInt(id, 10)
	}
	return strings.Join(partes, ",")
}

func idsDe(ctx context.Context, tx *sql.Tx, consulta string) ([]int64, error) {
	linhas, err := tx.QueryContext(ctx, consulta)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	ids := []int64{}
	for linhas.Next() {
		var id int64
		if err := linhas.Scan(&id); err != nil {
			return nil, err
		}
		ids = append(ids, id)
	}
	return ids, linhas.Err()
}

// FiltrarCopia corta a cópia do banco em `caminho` ao que o filtro escolheu,
// refaz a corrente do histórico com os eventos que ficaram e devolve os
// arquivos que precisam ir junto.
func FiltrarCopia(ctx context.Context, caminho string, f Filtro) (Conteudo, error) {
	var c Conteudo
	if len(f.Perfis) == 0 {
		return c, fmt.Errorf("escolha ao menos um perfil")
	}
	db, err := sql.Open("sqlite", "file:"+caminho+"?_pragma=foreign_keys(1)&_pragma=busy_timeout(5000)")
	if err != nil {
		return c, err
	}
	defer db.Close()
	db.SetMaxOpenConns(1)
	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		return c, err
	}
	defer tx.Rollback()

	perfis := lista(f.Perfis)
	condWs := "w.perfil_id IN (" + perfis + ")"
	if len(f.Workspaces) > 0 {
		condWs += " AND w.id IN (" + lista(f.Workspaces) + ")"
	}
	wsFicam, err := idsDe(ctx, tx, `SELECT w.id FROM workspaces w WHERE `+condWs)
	if err != nil {
		return c, err
	}
	ficaWs := lista(wsFicam)
	projSaem, err := idsDe(ctx, tx, `SELECT id FROM projetos WHERE workspace_id NOT IN (`+ficaWs+`)`)
	if err != nil {
		return c, err
	}
	condTarefa := `t.projeto_id IN (SELECT id FROM projetos WHERE workspace_id IN (` + ficaWs + `)) AND t.id NOT IN (` + lista(f.Fora) + `)`
	if f.ConcluidasDesde != "" {
		condTarefa += ` AND (t.coluna <> 'concluido' OR substr(COALESCE(NULLIF(t.concluida_em, ''), t.atualizado_em), 1, 10) >= '` + strings.ReplaceAll(f.ConcluidasDesde, "'", "") + `')`
	}
	tarefasSaem, err := idsDe(ctx, tx, `SELECT t.id FROM tarefas t WHERE NOT (`+condTarefa+`)`)
	if err != nil {
		return c, err
	}
	saem := lista(tarefasSaem)
	agentesSaem, err := idsDe(ctx, tx, `SELECT id FROM agentes WHERE tarefa_id IN (`+saem+`)`)
	if err != nil {
		return c, err
	}

	comandos := []string{
		// O histórico do que sai.
		`DELETE FROM eventos WHERE (perfil_id IS NOT NULL AND perfil_id NOT IN (` + perfis + `))
			OR tarefa_id IN (` + saem + `) OR projeto_id IN (` + lista(projSaem) + `) OR agente_id IN (` + lista(agentesSaem) + `)`,
		// Imagens das tarefas que saem: tiradas das lousas que ficam antes.
		`DELETE FROM lousa_elementos WHERE anexo_id IN (SELECT id FROM anexos WHERE tarefa_id IN (` + saem + `) OR perfil_id NOT IN (` + perfis + `))`,
		`DELETE FROM anexos WHERE tarefa_id IN (` + saem + `)`,
		`DELETE FROM fora_da_daily WHERE tarefa_id IN (` + saem + `)`,
		`DELETE FROM fora_da_sprint WHERE tarefa_id IN (` + saem + `)`,
		`DELETE FROM pauta WHERE tarefa_id IN (` + saem + `)`,
		`DELETE FROM tarefas WHERE id IN (` + saem + `)`,
		`DELETE FROM workspaces WHERE id NOT IN (` + ficaWs + `)`,
		`DELETE FROM perfis WHERE id NOT IN (` + perfis + `)`,
	}
	if !f.Bancos {
		comandos = append(comandos, `DELETE FROM conexoes_banco`)
	}
	if !f.Conhecimento {
		comandos = append(comandos, `DELETE FROM conhecimento`)
	}
	if !f.Rotinas {
		comandos = append(comandos, `DELETE FROM rotinas`)
	}
	if !f.Comandos {
		comandos = append(comandos, `DELETE FROM comandos`)
	}
	for _, q := range comandos {
		if _, err := tx.ExecContext(ctx, q); err != nil {
			return c, fmt.Errorf("cortando a cópia: %w", err)
		}
	}
	if err := refazerCorrente(ctx, tx); err != nil {
		return c, err
	}
	if err := verificarChaves(ctx, tx); err != nil {
		return c, err
	}

	// O que vai junto.
	ler := func(consulta string, f func(*sql.Rows) error) error {
		linhas, err := tx.QueryContext(ctx, consulta)
		if err != nil {
			return err
		}
		defer linhas.Close()
		for linhas.Next() {
			if err := f(linhas); err != nil {
				return err
			}
		}
		return linhas.Err()
	}
	passos := []struct {
		q string
		f func(*sql.Rows) error
	}{
		{`SELECT DISTINCT perfil_id, sha256, formato FROM anexos`, func(r *sql.Rows) error {
			var a AnexoNoPacote
			err := r.Scan(&a.Perfil, &a.Sha, &a.Formato)
			c.Anexos = append(c.Anexos, a)
			return err
		}},
		{`SELECT DISTINCT perfil_id, sha256 FROM paginas`, func(r *sql.Rows) error {
			a := AnexoNoPacote{Formato: "html"}
			err := r.Scan(&a.Perfil, &a.Sha)
			c.Paginas = append(c.Paginas, a)
			return err
		}},
		{`SELECT id, nome FROM conhecimento_arquivos`, func(r *sql.Rows) error {
			var a struct {
				ID   int64
				Nome string
			}
			err := r.Scan(&a.ID, &a.Nome)
			c.Conhecimento = append(c.Conhecimento, a)
			return err
		}},
		{`SELECT chave_segredo FROM conexoes_banco WHERE senha = 'chaveiro'`, func(r *sql.Rows) error {
			var s string
			err := r.Scan(&s)
			c.Segredos = append(c.Segredos, s)
			return err
		}},
		{`SELECT w.perfil_id, a.sessao FROM agentes a JOIN tarefas t ON t.id = a.tarefa_id JOIN projetos pr ON pr.id = t.projeto_id
			JOIN workspaces w ON w.id = pr.workspace_id WHERE a.sessao <> ''`, func(r *sql.Rows) error {
			var s SessaoNoPacote
			err := r.Scan(&s.Perfil, &s.ID)
			c.Sessoes = append(c.Sessoes, s)
			return err
		}},
		{`SELECT pr.id, pr.nome, pr.caminho, w.nome, p.nome FROM projetos pr JOIN workspaces w ON w.id = pr.workspace_id
			JOIN perfis p ON p.id = w.perfil_id ORDER BY p.nome, w.nome, pr.nome`, func(r *sql.Rows) error {
			var p ProjetoNoPacote
			err := r.Scan(&p.ID, &p.Nome, &p.Caminho, &p.Workspace, &p.Perfil)
			c.Projetos = append(c.Projetos, p)
			return err
		}},
		{`SELECT id FROM perfis`, func(r *sql.Rows) error {
			var id int64
			err := r.Scan(&id)
			c.Perfis = append(c.Perfis, id)
			return err
		}},
		{`SELECT perfil_id, ferramenta FROM contas_ia WHERE modo = 'separada'`, func(r *sql.Rows) error {
			var a struct {
				Perfil     int64
				Ferramenta string
			}
			err := r.Scan(&a.Perfil, &a.Ferramenta)
			c.Contas = append(c.Contas, a)
			return err
		}},
		{`SELECT COUNT(*) FROM tarefas`, func(r *sql.Rows) error { return r.Scan(&c.Tarefas) }},
	}
	for _, p := range passos {
		if err := ler(p.q, p.f); err != nil {
			return c, err
		}
	}
	if err := tx.Commit(); err != nil {
		return c, err
	}
	if _, err := db.ExecContext(ctx, `VACUUM`); err != nil {
		return c, err
	}
	return c, nil
}

// refazerCorrente recalcula hash_anterior e hash dos eventos que ficaram, na
// ordem: o histórico da cópia começa coerente, e a Colmeia de destino o
// confere ao abrir como confere o dela.
func refazerCorrente(ctx context.Context, tx *sql.Tx) error {
	linhas, err := tx.QueryContext(ctx, `SELECT id, momento, tipo, dados FROM eventos ORDER BY id`)
	if err != nil {
		return err
	}
	type ev struct {
		id                   int64
		momento, tipo, dados string
	}
	var todos []ev
	for linhas.Next() {
		var e ev
		if err := linhas.Scan(&e.id, &e.momento, &e.tipo, &e.dados); err != nil {
			linhas.Close()
			return err
		}
		todos = append(todos, e)
	}
	linhas.Close()
	anterior := ""
	for _, e := range todos {
		h := hashEvento(anterior, e.momento, e.tipo, e.dados)
		if _, err := tx.ExecContext(ctx, `UPDATE eventos SET hash_anterior = ?, hash = ? WHERE id = ?`, anterior, h, e.id); err != nil {
			return err
		}
		anterior = h
	}
	return nil
}

func verificarChaves(ctx context.Context, tx *sql.Tx) error {
	linhas, err := tx.QueryContext(ctx, `PRAGMA foreign_key_check`)
	if err != nil {
		return err
	}
	defer linhas.Close()
	if linhas.Next() {
		var tabela string
		var resto []any = make([]any, 3)
		for i := range resto {
			var x any
			resto[i] = &x
		}
		linhas.Scan(append([]any{&tabela}, resto...)...)
		return fmt.Errorf("a cópia ficou com uma ligação quebrada em %s", tabela)
	}
	return nil
}

// TrocarCaminhos aplica, no banco importado em `caminho`, as pastas dos
// projetos nesta máquina.
func TrocarCaminhos(ctx context.Context, caminho string, novos map[int64]string) error {
	if len(novos) == 0 {
		return nil
	}
	db, err := sql.Open("sqlite", "file:"+caminho+"?_pragma=busy_timeout(5000)")
	if err != nil {
		return err
	}
	defer db.Close()
	for id, novo := range novos {
		if novo == "" {
			continue
		}
		if _, err := db.ExecContext(ctx, `UPDATE projetos SET caminho = ? WHERE id = ?`, novo, id); err != nil {
			return err
		}
	}
	return nil
}
