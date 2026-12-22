package dados

import (
	"context"
	"database/sql"
	"errors"
	"time"
)

// GravarPlano troca o plano que o agente mostra na tela.
func (b *Banco) GravarPlano(ctx context.Context, agente int64, texto string) error {
	_, err := b.db.ExecContext(ctx, `INSERT INTO planos (agente_id, texto, atualizado_em) VALUES (?, ?, ?)
		ON CONFLICT (agente_id) DO UPDATE SET texto = excluded.texto, atualizado_em = excluded.atualizado_em`,
		agente, texto, time.Now().UTC().Format(time.RFC3339Nano))
	return err
}

// Plano devolve o plano que o agente mostrou e quando; vazio se não há.
func (b *Banco) Plano(ctx context.Context, agente int64) (string, time.Time, error) {
	var texto, momento string
	err := b.db.QueryRowContext(ctx, `SELECT texto, atualizado_em FROM planos WHERE agente_id = ?`, agente).Scan(&texto, &momento)
	if errors.Is(err, sql.ErrNoRows) {
		return "", time.Time{}, nil
	}
	if err != nil {
		return "", time.Time{}, err
	}
	quando, err := time.Parse(time.RFC3339Nano, momento)
	return texto, quando, err
}
