package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"errors"
	"os"
	"sort"
	"strings"
	"testing"
	"time"
)

// testStore opens the store on WAI_ACCOUNT_TEST_DSN with empty tables,
// waiting up to 30 s for Postgres to accept connections.
func testStore(t *testing.T) *store {
	t.Helper()
	dsn := os.Getenv("WAI_ACCOUNT_TEST_DSN")
	if dsn == "" {
		t.Skip("set WAI_ACCOUNT_TEST_DSN to run the Postgres tests")
	}
	ctx := context.Background()
	var st *store
	var err error
	for deadline := time.Now().Add(30 * time.Second); ; {
		if st, err = openStore(ctx, dsn); err == nil {
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("open store: %v", err)
		}
		time.Sleep(500 * time.Millisecond)
	}
	t.Cleanup(st.close)
	if _, err := st.db.Exec(ctx, "truncate accounts, sessions"); err != nil {
		t.Fatal(err)
	}
	return st
}

var t0 = time.Date(2026, 12, 1, 12, 0, 0, 0, time.UTC)

func TestStoreUpsertAccount(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	a, err := st.upsertAccount(ctx, GitHubUser{ID: 42, Login: "octo", AvatarURL: "https://a/1"}, t0)
	if err != nil {
		t.Fatal(err)
	}
	if a.GitHubID != 42 || a.Login != "octo" || a.AvatarURL != "https://a/1" || !a.CreatedAt.Equal(t0) || !a.LastSeen.Equal(t0) {
		t.Fatalf("created %+v", a)
	}
	later := t0.Add(time.Hour)
	b, err := st.upsertAccount(ctx, GitHubUser{ID: 42, Login: "octo2", AvatarURL: "https://a/2"}, later)
	if err != nil {
		t.Fatal(err)
	}
	if b.ID != a.ID || b.Login != "octo2" || b.AvatarURL != "https://a/2" || !b.CreatedAt.Equal(t0) || !b.LastSeen.Equal(later) {
		t.Fatalf("updated %+v, first %+v", b, a)
	}
	var n int
	st.db.QueryRow(ctx, "select count(*) from accounts").Scan(&n)
	if n != 1 {
		t.Fatalf("%d accounts, want 1", n)
	}
}

func TestStoreSessionHashedLookedUpAndRenewed(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	a, _ := st.upsertAccount(ctx, GitHubUser{ID: 7, Login: "x", AvatarURL: "u"}, t0)
	if err := st.createSession(ctx, a.ID, "tok-1", t0); err != nil {
		t.Fatal(err)
	}
	var hash []byte
	var exp time.Time
	st.db.QueryRow(ctx, "select token_hash, expires_at from sessions").Scan(&hash, &exp)
	want := sha256.Sum256([]byte("tok-1"))
	if !bytes.Equal(hash, want[:]) || !exp.Equal(t0.Add(sessionTTL)) {
		t.Fatalf("hash %x exp %v", hash, exp)
	}

	at := t0.Add(30 * 24 * time.Hour)
	got, err := st.sessionAccount(ctx, "tok-1", at)
	if err != nil || got.ID != a.ID {
		t.Fatalf("lookup: %+v %v", got, err)
	}
	st.db.QueryRow(ctx, "select expires_at from sessions").Scan(&exp)
	if !exp.Equal(at.Add(90 * 24 * time.Hour)) {
		t.Fatalf("renewed to %v, want %v", exp, at.Add(90*24*time.Hour))
	}
	if !got.LastSeen.Equal(at) {
		t.Fatalf("last_seen %v, want %v", got.LastSeen, at)
	}

	if _, err := st.sessionAccount(ctx, "unknown", at); !errors.Is(err, errNoSession) {
		t.Fatalf("unknown: %v", err)
	}
	if _, err := st.sessionAccount(ctx, "tok-1", at.Add(91*24*time.Hour)); !errors.Is(err, errNoSession) {
		t.Fatalf("expired: %v", err)
	}
}

func TestStoreDeleteSession(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	a, _ := st.upsertAccount(ctx, GitHubUser{ID: 7, Login: "x", AvatarURL: "u"}, t0)
	st.createSession(ctx, a.ID, "keep", t0)
	st.createSession(ctx, a.ID, "drop", t0)
	if err := st.deleteSession(ctx, "drop"); err != nil {
		t.Fatal(err)
	}
	if _, err := st.sessionAccount(ctx, "drop", t0); !errors.Is(err, errNoSession) {
		t.Fatalf("deleted session still valid: %v", err)
	}
	if _, err := st.sessionAccount(ctx, "keep", t0); err != nil {
		t.Fatalf("other session gone: %v", err)
	}
}

func TestStoreKeyCreatedOnce(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	a, _ := st.upsertAccount(ctx, GitHubUser{ID: 7, Login: "x", AvatarURL: "u"}, t0)
	b, _ := st.upsertAccount(ctx, GitHubUser{ID: 8, Login: "y", AvatarURL: "u"}, t0)
	k1, err := st.key(ctx, a.ID)
	if err != nil || len(k1) != 32 {
		t.Fatalf("key %x %v", k1, err)
	}
	k2, _ := st.key(ctx, a.ID)
	if !bytes.Equal(k1, k2) {
		t.Fatal("key changed on the second request")
	}
	kb, _ := st.key(ctx, b.ID)
	if bytes.Equal(k1, kb) {
		t.Fatal("two accounts share a key")
	}
}

func TestStoreDeleteAccount(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	a, _ := st.upsertAccount(ctx, GitHubUser{ID: 7, Login: "x", AvatarURL: "u"}, t0)
	st.createSession(ctx, a.ID, "tok", t0)
	st.key(ctx, a.ID)
	if err := st.deleteAccount(ctx, a.ID); err != nil {
		t.Fatal(err)
	}
	var accounts, sessions int
	st.db.QueryRow(ctx, "select count(*) from accounts").Scan(&accounts)
	st.db.QueryRow(ctx, "select count(*) from sessions").Scan(&sessions)
	if accounts != 0 || sessions != 0 {
		t.Fatalf("left %d accounts, %d sessions", accounts, sessions)
	}
}

func TestStorePurge(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	old, _ := st.upsertAccount(ctx, GitHubUser{ID: 1, Login: "old", AvatarURL: "u"}, t0)
	st.createSession(ctx, old.ID, "old-tok", t0)
	now := t0.AddDate(0, 24, 1)
	fresh, _ := st.upsertAccount(ctx, GitHubUser{ID: 2, Login: "fresh", AvatarURL: "u"}, now.AddDate(0, -23, 0))
	st.createSession(ctx, fresh.ID, "expired", now.Add(-sessionTTL-time.Hour))
	st.createSession(ctx, fresh.ID, "live", now)

	if err := st.purge(ctx, now); err != nil {
		t.Fatal(err)
	}
	var logins []string
	rows, _ := st.db.Query(ctx, "select login from accounts")
	for rows.Next() {
		var l string
		rows.Scan(&l)
		logins = append(logins, l)
	}
	if strings.Join(logins, ",") != "fresh" {
		t.Fatalf("accounts left %v, want [fresh]", logins)
	}
	var n int
	st.db.QueryRow(ctx, "select count(*) from sessions").Scan(&n)
	if n != 1 {
		t.Fatalf("%d sessions left, want only the live one", n)
	}
	if _, err := st.sessionAccount(ctx, "live", now); err != nil {
		t.Fatalf("live session purged: %v", err)
	}
}

func TestStoreHasNoTokenOrEmailColumn(t *testing.T) {
	st, ctx := testStore(t), context.Background()
	rows, err := st.db.Query(ctx, `select table_name || '.' || column_name from information_schema.columns
		where table_schema = current_schema() and table_name in ('accounts', 'sessions')`)
	if err != nil {
		t.Fatal(err)
	}
	var cols []string
	for rows.Next() {
		var c string
		rows.Scan(&c)
		cols = append(cols, c)
	}
	sort.Strings(cols)
	want := []string{
		"accounts.avatar_url", "accounts.created_at", "accounts.github_id", "accounts.id",
		"accounts.last_seen", "accounts.login", "accounts.sync_key",
		"sessions.account_id", "sessions.expires_at", "sessions.token_hash",
	}
	if strings.Join(cols, " ") != strings.Join(want, " ") {
		t.Fatalf("columns\n got %v\nwant %v", cols, want)
	}
}
