package main

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"errors"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

const (
	sessionTTL = 90 * 24 * time.Hour
	// Accounts with no request for this many months are deleted (SRV-10).
	inactiveMonths = 24
)

var errNoSession = errors.New("no such session")

const schema = `
create table if not exists accounts (
  id          bigserial primary key,
  github_id   bigint unique not null,
  login       text not null,
  avatar_url  text not null,
  sync_key    bytea,
  created_at  timestamptz not null default now(),
  last_seen   timestamptz not null default now()
);
create table if not exists sessions (
  token_hash  bytea primary key,
  account_id  bigint not null references accounts(id) on delete cascade,
  expires_at  timestamptz not null
);`

// GitHubUser is what GitHub says about a token's owner.
type GitHubUser struct {
	ID        int64  `json:"id"`
	Login     string `json:"login"`
	AvatarURL string `json:"avatar_url"`
}

// Account is one row of accounts, without its key.
type Account struct {
	ID        int64
	GitHubID  int64
	Login     string
	AvatarURL string
	CreatedAt time.Time
	LastSeen  time.Time
}

type store struct{ db *pgxpool.Pool }

// openStore connects and creates the tables when missing.
func openStore(ctx context.Context, dsn string) (*store, error) {
	db, err := pgxpool.New(ctx, dsn)
	if err != nil {
		return nil, err
	}
	if _, err := db.Exec(ctx, schema); err != nil {
		db.Close()
		return nil, err
	}
	return &store{db: db}, nil
}

func (s *store) close() { s.db.Close() }

func hashToken(token string) []byte {
	h := sha256.Sum256([]byte(token))
	return h[:]
}

const accountCols = "id, github_id, login, avatar_url, created_at, last_seen"

func scanAccount(row pgx.Row) (Account, error) {
	var a Account
	err := row.Scan(&a.ID, &a.GitHubID, &a.Login, &a.AvatarURL, &a.CreatedAt, &a.LastSeen)
	return a, err
}

// upsertAccount creates the account of a GitHub user, or updates its login
// and avatar.
func (s *store) upsertAccount(ctx context.Context, u GitHubUser, now time.Time) (Account, error) {
	return scanAccount(s.db.QueryRow(ctx, `
		insert into accounts (github_id, login, avatar_url, created_at, last_seen)
		values ($1, $2, $3, $4, $4)
		on conflict (github_id) do update
		set login = excluded.login, avatar_url = excluded.avatar_url, last_seen = excluded.last_seen
		returning `+accountCols, u.ID, u.Login, u.AvatarURL, now))
}

// createSession stores only the token's SHA-256.
func (s *store) createSession(ctx context.Context, accountID int64, token string, now time.Time) error {
	_, err := s.db.Exec(ctx, "insert into sessions (token_hash, account_id, expires_at) values ($1, $2, $3)",
		hashToken(token), accountID, now.Add(sessionTTL))
	return err
}

// sessionAccount returns the account of a live session, renewing the session
// to sessionTTL from now and marking the account seen.
func (s *store) sessionAccount(ctx context.Context, token string, now time.Time) (Account, error) {
	a, err := scanAccount(s.db.QueryRow(ctx, `
		with live as (
		  update sessions set expires_at = $3
		  where token_hash = $1 and expires_at > $2
		  returning account_id
		)
		update accounts set last_seen = $2 from live
		where accounts.id = live.account_id
		returning `+accountCols, hashToken(token), now, now.Add(sessionTTL)))
	if errors.Is(err, pgx.ErrNoRows) {
		return Account{}, errNoSession
	}
	return a, err
}

func (s *store) deleteSession(ctx context.Context, token string) error {
	_, err := s.db.Exec(ctx, "delete from sessions where token_hash = $1", hashToken(token))
	return err
}

// key returns the account's 32-byte sync key, creating it on the first call.
func (s *store) key(ctx context.Context, accountID int64) ([]byte, error) {
	fresh := make([]byte, 32)
	if _, err := rand.Read(fresh); err != nil {
		return nil, err
	}
	var k []byte
	err := s.db.QueryRow(ctx, `
		update accounts set sync_key = coalesce(sync_key, $2) where id = $1
		returning sync_key`, accountID, fresh).Scan(&k)
	return k, err
}

// deleteAccount removes the account, its key and (by cascade) its sessions.
func (s *store) deleteAccount(ctx context.Context, accountID int64) error {
	_, err := s.db.Exec(ctx, "delete from accounts where id = $1", accountID)
	return err
}

// purge deletes inactive accounts and expired sessions.
func (s *store) purge(ctx context.Context, now time.Time) error {
	if _, err := s.db.Exec(ctx, "delete from accounts where last_seen < $1", now.AddDate(0, -inactiveMonths, 0)); err != nil {
		return err
	}
	_, err := s.db.Exec(ctx, "delete from sessions where expires_at <= $1", now)
	return err
}
