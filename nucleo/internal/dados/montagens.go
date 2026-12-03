package dados

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"strings"
)

// A montagem de cada tarefa para a reunião (pacote montagem): o tópico e a
// frase do slide e os cartões da coluna na lousa da reunião. Fica fora da
// corrente de eventos, como as notas (decisão 0006): é refeita a cada
// mudança da tarefa e pode ser apagada. Uma por tarefa e por reunião: a da
// daily sai da nota da daily do dia, a da sprint da nota da sprint (decisão
// 0028); cada lousa da reunião monta a partir da sua. O período diz de qual
// dia ou sprint ela é: a de outro período não vale mais. Os cartões ficam como o JSON
// do pacote montagem, que este pacote não importa (quem monta é a API).

// Montagem é a montagem guardada de uma tarefa.
type Montagem struct {
	TarefaID  int64           `json:"tarefa_id"`
	Reuniao   string          `json:"reuniao"`
	Periodo   string          `json:"periodo"`
	Topico    string          `json:"topico"`
	Frase     string          `json:"frase"`
	Cartoes   json.RawMessage `json:"cartoes"`
	Origem    string          `json:"origem"`
	Base      string          `json:"base,omitempty"`
	MontadaEm string          `json:"montada_em"`
}

// A origem: 'simples' e 'montador' são automáticas; 'sua' é a editada na
// tela e 'agente' a escrita pelo agente da tarefa, que nada troca sozinho
// (versões 17 e 19; a migração está em migrarMontagens). A reunião e o
// período entraram na versão 20.
const colunasTabelaMontagens = `
	tarefa_id INTEGER NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
	reuniao TEXT NOT NULL DEFAULT 'daily' CHECK (reuniao IN ('daily', 'sprint')),
	periodo TEXT NOT NULL DEFAULT '',
	topico TEXT NOT NULL,
	frase TEXT NOT NULL,
	cartoes TEXT NOT NULL,
	origem TEXT NOT NULL CHECK (origem IN ('simples', 'montador', 'sua', 'agente')),
	base TEXT NOT NULL DEFAULT '',
	montada_em TEXT NOT NULL,
	PRIMARY KEY (tarefa_id, reuniao)
`

const esquemaMontagens = `
CREATE TABLE IF NOT EXISTS montagens (` + colunasTabelaMontagens + `);
`

// ReuniaoValida: daily ou sprint.
func ReuniaoValida(r string) bool { return r == "daily" || r == "sprint" }

// GuardarMontagem grava (ou troca) a montagem da tarefa nesta reunião.
func (b *Banco) GuardarMontagem(ctx context.Context, m Montagem) (Montagem, error) {
	if m.TarefaID <= 0 || strings.TrimSpace(m.Topico) == "" || len(m.Cartoes) == 0 || !json.Valid(m.Cartoes) {
		return m, ErrInvalido{"a montagem precisa da tarefa, do tópico e de um cartão"}
	}
	if m.Origem != "simples" && m.Origem != "montador" && m.Origem != "sua" && m.Origem != "agente" {
		return m, ErrInvalido{"origem da montagem desconhecida"}
	}
	if !ReuniaoValida(m.Reuniao) {
		return m, ErrInvalido{"a reunião da montagem é daily ou sprint"}
	}
	cartoes := []byte(m.Cartoes)
	m.MontadaEm = agora()
	err := b.emTransacao(ctx, func(tx *transacao) error {
		var existe int64
		if err := tx.QueryRowContext(ctx, `SELECT id FROM tarefas WHERE id = ?`, m.TarefaID).Scan(&existe); errors.Is(err, sql.ErrNoRows) {
			return ErrNaoEncontrado
		} else if err != nil {
			return err
		}
		_, err := tx.ExecContext(ctx, `INSERT INTO montagens (tarefa_id, reuniao, periodo, topico, frase, cartoes, origem, base, montada_em) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
			ON CONFLICT (tarefa_id, reuniao) DO UPDATE SET periodo = excluded.periodo, topico = excluded.topico, frase = excluded.frase, cartoes = excluded.cartoes,
			origem = excluded.origem, base = excluded.base, montada_em = excluded.montada_em`,
			m.TarefaID, m.Reuniao, m.Periodo, m.Topico, m.Frase, string(cartoes), m.Origem, m.Base, m.MontadaEm)
		return err
	})
	return m, err
}

const colunasMontagem = `tarefa_id, reuniao, periodo, topico, frase, cartoes, origem, base, montada_em`

func escanearMontagem(l escaneavel) (Montagem, error) {
	var m Montagem
	var cartoes string
	if err := l.Scan(&m.TarefaID, &m.Reuniao, &m.Periodo, &m.Topico, &m.Frase, &cartoes, &m.Origem, &m.Base, &m.MontadaEm); err != nil {
		return m, err
	}
	m.Cartoes = json.RawMessage(cartoes)
	return m, nil
}

// MontagemDaTarefa lê a montagem da tarefa nesta reunião e período (ok
// false se ainda não há, ou se a guardada é de outro dia ou sprint).
func (b *Banco) MontagemDaTarefa(ctx context.Context, tarefa int64, reuniao, periodo string) (Montagem, bool, error) {
	m, err := escanearMontagem(b.db.QueryRowContext(ctx, `SELECT `+colunasMontagem+` FROM montagens WHERE tarefa_id = ? AND reuniao = ?`, tarefa, reuniao))
	if errors.Is(err, sql.ErrNoRows) || err == nil && m.Periodo != periodo {
		return Montagem{}, false, nil
	}
	return m, err == nil, err
}

// MontagensDasTarefas lê as montagens das tarefas dadas nesta reunião e
// período, por tarefa.
func (b *Banco) MontagensDasTarefas(ctx context.Context, tarefas []int64, reuniao, periodo string) (map[int64]Montagem, error) {
	por := map[int64]Montagem{}
	if len(tarefas) == 0 {
		return por, nil
	}
	args := make([]any, len(tarefas))
	for i, t := range tarefas {
		args[i] = t
	}
	args = append(args, reuniao, periodo)
	linhas, err := b.db.QueryContext(ctx, `SELECT `+colunasMontagem+` FROM montagens WHERE tarefa_id IN (?`+strings.Repeat(`, ?`, len(tarefas)-1)+`) AND reuniao = ? AND periodo = ?`, args...)
	if err != nil {
		return nil, err
	}
	defer linhas.Close()
	for linhas.Next() {
		m, err := escanearMontagem(linhas)
		if err != nil {
			return nil, err
		}
		por[m.TarefaID] = m
	}
	return por, linhas.Err()
}
