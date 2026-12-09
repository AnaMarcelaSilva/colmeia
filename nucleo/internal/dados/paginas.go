package dados

import (
	"context"
	"database/sql"
	"errors"
	"strings"
)

// Pagina é uma página HTML que um agente publicou na tarefa (uma explicação,
// a arquitetura do Archify): o HTML fica guardado fora do repositório, pelo
// sha256, e a Colmeia mostra dentro da aba Arquivos. AnexoID é a imagem dela
// que foi levada para a daily (0 enquanto não foi).
type Pagina struct {
	ID       int64  `json:"id"`
	PerfilID int64  `json:"perfil_id"`
	TarefaID int64  `json:"tarefa_id"`
	Titulo   string `json:"titulo"`
	Sha256   string `json:"sha256"`
	Bytes    int    `json:"bytes"`
	CriadoEm string `json:"criado_em"`
	AnexoID  int64  `json:"anexo_id,omitempty"`
	// Fechada: no slide da reunião, a seção da página fica fechada (só o
	// título); vale para todas as reuniões, do jeito que ela deixou.
	Fechada bool `json:"fechada,omitempty"`
}

const colunasPaginas = `
	id INTEGER PRIMARY KEY,
	perfil_id INTEGER NOT NULL REFERENCES perfis(id) ON DELETE CASCADE,
	tarefa_id INTEGER NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
	titulo TEXT NOT NULL,
	sha256 TEXT NOT NULL,
	bytes INTEGER NOT NULL,
	criado_em TEXT NOT NULL,
	anexo_id INTEGER NOT NULL DEFAULT 0,
	removida INTEGER NOT NULL DEFAULT 0,
	fechada INTEGER NOT NULL DEFAULT 0
`

// NovaPagina é o que a API sabe ao receber o HTML.
type NovaPagina struct {
	Perfil, Tarefa, Agente int64
	Titulo, Sha256         string
	Bytes                  int
}

// CriarPagina guarda a página na tarefa. Publicar de novo com o mesmo
// título troca a anterior (o agente refaz a explicação sem empilhar cópias).
func (b *Banco) CriarPagina(ctx context.Context, n NovaPagina) (Pagina, error) {
	titulo, err := nomeValido("O título", n.Titulo, 120)
	if err != nil {
		return Pagina{}, err
	}
	p := Pagina{PerfilID: n.Perfil, TarefaID: n.Tarefa, Titulo: titulo, Sha256: n.Sha256, Bytes: n.Bytes, CriadoEm: agora()}
	err = b.emTransacao(ctx, func(tx *transacao) error {
		var projeto int64
		if err := tx.QueryRowContext(ctx, `SELECT projeto_id FROM tarefas WHERE id = ?`, n.Tarefa).Scan(&projeto); errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		} else if err != nil {
			return err
		}
		perfil, _, err := donoDoProjeto(ctx, tx, projeto)
		if err != nil {
			return err
		}
		if perfil != n.Perfil {
			return ErrNaoEncontrado
		}
		if _, err := tx.ExecContext(ctx, `UPDATE paginas SET removida = 1 WHERE tarefa_id = ? AND titulo = ? AND removida = 0`, n.Tarefa, titulo); err != nil {
			return err
		}
		r, err := tx.ExecContext(ctx, `INSERT INTO paginas (perfil_id, tarefa_id, titulo, sha256, bytes, criado_em) VALUES (?, ?, ?, ?, ?, ?)`,
			p.PerfilID, p.TarefaID, p.Titulo, p.Sha256, p.Bytes, p.CriadoEm)
		if err != nil {
			return err
		}
		p.ID, _ = r.LastInsertId()
		escopo := Escopo{Perfil: n.Perfil, Projeto: projeto, Tarefa: n.Tarefa, Agente: n.Agente}
		return registrar(ctx, tx, "pagina.publicada", escopo, map[string]any{"pagina": p.ID, "titulo": p.Titulo})
	})
	return p, err
}

// O anexo só conta enquanto não foi removido (tirado do slide pelo ×).
const colunasPagina = `id, perfil_id, tarefa_id, titulo, sha256, bytes, criado_em,
	CASE WHEN EXISTS (SELECT 1 FROM anexos WHERE anexos.id = paginas.anexo_id AND anexos.removido = 0) THEN anexo_id ELSE 0 END, fechada`

func escanearPagina(l escaneavel, p *Pagina) error {
	return l.Scan(&p.ID, &p.PerfilID, &p.TarefaID, &p.Titulo, &p.Sha256, &p.Bytes, &p.CriadoEm, &p.AnexoID, &p.Fechada)
}

// PaginasDosAnexos: as páginas que viraram estes anexos, pelo anexo.
func (b *Banco) PaginasDosAnexos(ctx context.Context, anexos []int64) (map[int64]Pagina, error) {
	m := map[int64]Pagina{}
	if len(anexos) == 0 {
		return m, nil
	}
	args := make([]any, len(anexos))
	for i, a := range anexos {
		args[i] = a
	}
	linhas, err := b.db.QueryContext(ctx, `SELECT `+colunasPagina+` FROM paginas WHERE removida = 0 AND anexo_id IN (?`+strings.Repeat(`, ?`, len(anexos)-1)+`)`, args...)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	for linhas.Next() {
		var p Pagina
		if err := escanearPagina(linhas, &p); err != nil {
			return nil, err
		}
		if p.AnexoID != 0 {
			m[p.AnexoID] = p
		}
	}
	return m, linhas.Err()
}

// FecharPagina guarda se a seção da página fica fechada no slide.
func (b *Banco) FecharPagina(ctx context.Context, id int64, fechada bool) error {
	r, err := b.db.ExecContext(ctx, `UPDATE paginas SET fechada = ? WHERE id = ? AND removida = 0`, fechada, id)
	if err != nil {
		return err
	}
	if n, _ := r.RowsAffected(); n == 0 {
		return ErrNaoEncontrado
	}
	return nil
}

// Pagina devolve a página (não removida).
func (b *Banco) Pagina(ctx context.Context, id int64) (Pagina, error) {
	var p Pagina
	err := escanearPagina(b.db.QueryRowContext(ctx, `SELECT `+colunasPagina+` FROM paginas WHERE id = ? AND removida = 0`, id), &p)
	if errors.Is(err, sql.ErrNoRows) {
		return p, ErrNaoEncontrado
	}
	return p, err
}

// PaginasDaTarefa: as páginas da tarefa, da mais nova para a mais antiga.
func (b *Banco) PaginasDaTarefa(ctx context.Context, tarefa int64) ([]Pagina, error) {
	linhas, err := b.db.QueryContext(ctx, `SELECT `+colunasPagina+` FROM paginas WHERE tarefa_id = ? AND removida = 0 ORDER BY id DESC`, tarefa)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	lista := []Pagina{}
	for linhas.Next() {
		var p Pagina
		if err := escanearPagina(linhas, &p); err != nil {
			return nil, err
		}
		lista = append(lista, p)
	}
	return lista, linhas.Err()
}

// ShaDePaginaEmUso diz se ainda há página (mesmo removida) com o HTML: o arquivo só
// sai do disco quando ninguém mais aponta para ele.
func (b *Banco) ShaDePaginaEmUso(ctx context.Context, sha string) (bool, error) {
	var n int
	err := b.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM paginas WHERE sha256 = ? AND removida = 0`, sha).Scan(&n)
	return n > 0, err
}

// PaginaNaDaily guarda o anexo com a imagem da página.
func (b *Banco) PaginaNaDaily(ctx context.Context, id, anexo int64) error {
	r, err := b.db.ExecContext(ctx, `UPDATE paginas SET anexo_id = ? WHERE id = ? AND removida = 0`, anexo, id)
	if err != nil {
		return err
	}
	if n, _ := r.RowsAffected(); n == 0 {
		return ErrNaoEncontrado
	}
	return nil
}

// RemoverPagina tira a página da tarefa (a imagem que foi para a daily fica).
func (b *Banco) RemoverPagina(ctx context.Context, p Pagina) error {
	return b.emTransacao(ctx, func(tx *transacao) error {
		if _, err := tx.ExecContext(ctx, `UPDATE paginas SET removida = 1 WHERE id = ?`, p.ID); err != nil {
			return err
		}
		return registrar(ctx, tx, "pagina.removida", Escopo{Perfil: p.PerfilID, Tarefa: p.TarefaID}, map[string]any{"pagina": p.ID})
	})
}
