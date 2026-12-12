package main

import (
	"context"
	"net/http"
	"testing"
	"time"
)

func count(t *testing.T, e *testEnv, query string, args ...any) int {
	t.Helper()
	var n int
	if err := e.srv.store.db.QueryRow(context.Background(), query, args...).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

func TestDeleteAccountRemovesEverything(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":1,"login":"gone","avatar_url":"u"}`)
	e.gh.set("gho_b", `{"id":2,"login":"stays","avatar_url":"u"}`)
	a1 := e.signIn(t, "gho_a")
	a2 := e.signIn(t, "gho_a")
	b := e.signIn(t, "gho_b")
	e.do("GET", "/v1/key", "", bearer(a1.Session))
	e.do("GET", "/v1/key", "", bearer(b.Session))

	if w := e.do("DELETE", "/v1/account", "", nil); w.Code != http.StatusUnauthorized {
		t.Fatalf("delete without session = %d, want 401", w.Code)
	}
	if w := e.do("DELETE", "/v1/account", "", bearer(a1.Session)); w.Code != http.StatusNoContent {
		t.Fatalf("delete = %d, want 204", w.Code)
	}
	if n := count(t, e, "select count(*) from accounts where github_id = 1"); n != 0 {
		t.Fatal("account row left")
	}
	if n := count(t, e, "select count(*) from sessions where account_id = $1", a1.Account.ID); n != 0 {
		t.Fatalf("%d sessions left", n)
	}
	for _, s := range []string{a1.Session, a2.Session} {
		if w := e.do("GET", "/v1/key", "", bearer(s)); w.Code != http.StatusUnauthorized {
			t.Fatalf("deleted account's session = %d, want 401", w.Code)
		}
	}
	if n := count(t, e, "select count(*) from accounts where github_id = 2 and sync_key is not null"); n != 1 {
		t.Fatal("another account was touched")
	}
	if w := e.do("GET", "/v1/me", "", bearer(b.Session)); w.Code != http.StatusOK {
		t.Fatalf("other account's session = %d", w.Code)
	}
}

func TestPurgeDeletesInactiveAccounts(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_idle", `{"id":1,"login":"idle","avatar_url":"u"}`)
	e.gh.set("gho_used", `{"id":2,"login":"used","avatar_url":"u"}`)
	idle := e.signIn(t, "gho_idle")
	e.do("GET", "/v1/key", "", bearer(idle.Session))
	used := e.signIn(t, "gho_used")
	// A request 80 days later counts as activity.
	e.now = t0.Add(80 * 24 * time.Hour)
	if w := e.do("GET", "/v1/me", "", bearer(used.Session)); w.Code != http.StatusOK {
		t.Fatalf("me = %d", w.Code)
	}

	e.now = t0.AddDate(0, 24, 1)
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() { e.srv.purgeLoop(ctx, time.Hour); close(done) }()
	defer func() { cancel(); <-done }()

	deadline := time.Now().Add(5 * time.Second)
	for count(t, e, "select count(*) from accounts where github_id = 1") != 0 {
		if time.Now().After(deadline) {
			t.Fatal("idle account not purged")
		}
		time.Sleep(20 * time.Millisecond)
	}
	if n := count(t, e, "select count(*) from sessions where account_id = $1", idle.Account.ID); n != 0 {
		t.Fatalf("%d sessions of the purged account left", n)
	}
	if n := count(t, e, "select count(*) from accounts where github_id = 2"); n != 1 {
		t.Fatal("account active within 24 months was purged")
	}
}
