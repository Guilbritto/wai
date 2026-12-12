package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"
)

// fakeGitHub answers the token check with whatever user is set; a token not
// in users is not ours (404).
type fakeGitHub struct {
	mu    sync.Mutex
	users map[string]string // token -> user JSON
}

func (f *fakeGitHub) set(token, userJSON string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.users[token] = userJSON
}

func (f *fakeGitHub) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	var body struct {
		AccessToken string `json:"access_token"`
	}
	json.NewDecoder(r.Body).Decode(&body)
	f.mu.Lock()
	u, ok := f.users[body.AccessToken]
	f.mu.Unlock()
	if !ok {
		w.WriteHeader(http.StatusNotFound)
		return
	}
	w.Write([]byte(`{"token":"` + body.AccessToken + `","user":` + u + `}`))
}

type testEnv struct {
	srv *server
	h   http.Handler
	gh  *fakeGitHub
	now time.Time
}

func newTestEnv(t *testing.T) *testEnv {
	t.Helper()
	st := testStore(t)
	gh := &fakeGitHub{users: map[string]string{}}
	fake := httptest.NewServer(gh)
	t.Cleanup(fake.Close)
	e := &testEnv{gh: gh, now: t0}
	e.srv = newServer(Config{ClientID: "Iv1.abc", ClientSecret: "s"}, st, newGitHub(fake.URL, "Iv1.abc", "s"))
	e.srv.now = func() time.Time { return e.now }
	e.h = e.srv.handler()
	return e
}

func (e *testEnv) do(method, path, body string, header map[string]string) *httptest.ResponseRecorder {
	r := httptest.NewRequest(method, path, strings.NewReader(body))
	r.Header.Set("X-Forwarded-Proto", "https")
	r.Header.Set("X-Forwarded-For", "198.51.100.1")
	for k, v := range header {
		r.Header.Set(k, v)
	}
	return serve(e.h, r)
}

type sessionResp struct {
	Session string `json:"session"`
	Account struct {
		ID        int64  `json:"id"`
		Login     string `json:"login"`
		AvatarURL string `json:"avatar_url"`
	} `json:"account"`
}

func (e *testEnv) signIn(t *testing.T, token string) sessionResp {
	t.Helper()
	w := e.do("POST", "/v1/sessions", `{"github_token":"`+token+`"}`, nil)
	if w.Code != http.StatusCreated {
		t.Fatalf("sign-in = %d %s", w.Code, w.Body)
	}
	var s sessionResp
	if err := json.Unmarshal(w.Body.Bytes(), &s); err != nil {
		t.Fatal(err)
	}
	return s
}

func TestSessionCreatesAccountWithOnlyIdentity(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":583231,"login":"octocat","avatar_url":"https://av/1","email":"octo@example.com","name":"Mona"}`)
	s := e.signIn(t, "gho_a")
	if s.Session == "" || s.Account.Login != "octocat" || s.Account.AvatarURL != "https://av/1" || s.Account.ID == 0 {
		t.Fatalf("response %+v", s)
	}
	ctx := context.Background()
	rows, _ := e.srv.store.db.Query(ctx, "select github_id, login, avatar_url, sync_key, created_at, last_seen from accounts")
	n := 0
	for rows.Next() {
		n++
		var gid int64
		var login, avatar string
		var key []byte
		var created, seen time.Time
		rows.Scan(&gid, &login, &avatar, &key, &created, &seen)
		if gid != 583231 || login != "octocat" || avatar != "https://av/1" || key != nil || !created.Equal(t0) || !seen.Equal(t0) {
			t.Fatalf("row %d %q %q %x %v %v", gid, login, avatar, key, created, seen)
		}
	}
	if n != 1 {
		t.Fatalf("%d accounts, want 1", n)
	}
}

func TestSessionReusesAccountAndUpdatesProfile(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_1", `{"id":9,"login":"old","avatar_url":"https://av/old"}`)
	first := e.signIn(t, "gho_1")
	e.now = t0.Add(time.Hour)
	e.gh.set("gho_2", `{"id":9,"login":"new","avatar_url":"https://av/new"}`)
	second := e.signIn(t, "gho_2")
	if second.Account.ID != first.Account.ID {
		t.Fatalf("new account %d, want reuse of %d", second.Account.ID, first.Account.ID)
	}
	if second.Account.Login != "new" || second.Account.AvatarURL != "https://av/new" {
		t.Fatalf("profile not updated: %+v", second.Account)
	}
	if second.Session == first.Session {
		t.Fatal("same session issued twice")
	}
	ctx := context.Background()
	var accounts, sessions int
	var login string
	e.srv.store.db.QueryRow(ctx, "select count(*), max(login) from accounts").Scan(&accounts, &login)
	e.srv.store.db.QueryRow(ctx, "select count(*) from sessions").Scan(&sessions)
	if accounts != 1 || login != "new" || sessions != 2 {
		t.Fatalf("accounts=%d login=%q sessions=%d", accounts, login, sessions)
	}
}

func TestSessionStoredAsHash(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":1,"login":"a","avatar_url":"u"}`)
	s := e.signIn(t, "gho_a")
	raw, err := base64.RawURLEncoding.DecodeString(s.Session)
	if err != nil || len(raw) != 32 {
		t.Fatalf("session %q: %d bytes, %v; want 32 random bytes in base64url", s.Session, len(raw), err)
	}
	var stored []byte
	var n int
	e.srv.store.db.QueryRow(context.Background(), "select token_hash, count(*) over () from sessions").Scan(&stored, &n)
	want := sha256.Sum256([]byte(s.Session))
	if n != 1 || !bytes.Equal(stored, want[:]) {
		t.Fatalf("stored %x, want sha256 %x", stored, want)
	}
}

func TestNoGithubTokenOrEmailStored(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_very_secret", `{"id":5,"login":"l","avatar_url":"u","email":"me@example.com"}`)
	s := e.signIn(t, "gho_very_secret")
	ctx := context.Background()
	var tables []string
	rows, _ := e.srv.store.db.Query(ctx, "select table_name from information_schema.tables where table_schema = current_schema() order by 1")
	for rows.Next() {
		var n string
		rows.Scan(&n)
		tables = append(tables, n)
	}
	if strings.Join(tables, ",") != "accounts,sessions" {
		t.Fatalf("tables %v, want only accounts and sessions", tables)
	}
	var dump string
	e.srv.store.db.QueryRow(ctx, `select coalesce((select string_agg(row_to_json(a)::text, ' ') from accounts a), '') || ' ' ||
		coalesce((select string_agg(row_to_json(s)::text, ' ') from sessions s), '')`).Scan(&dump)
	for _, secret := range []string{"gho_very_secret", "me@example.com", s.Session} {
		if strings.Contains(dump, secret) {
			t.Fatalf("database holds %q: %s", secret, dump)
		}
	}
}

func TestForeignTokenIs401(t *testing.T) {
	e := newTestEnv(t)
	if w := e.do("POST", "/v1/sessions", `{"github_token":"gho_other_app"}`, nil); w.Code != http.StatusUnauthorized {
		t.Fatalf("foreign token = %d, want 401", w.Code)
	}
	var n int
	e.srv.store.db.QueryRow(context.Background(), "select count(*) from accounts").Scan(&n)
	if n != 0 {
		t.Fatalf("%d accounts created for a foreign token", n)
	}
	if w := e.do("POST", "/v1/sessions", `{"github_token":"`+strings.Repeat("x", 5000)+`"}`, nil); w.Code != http.StatusRequestEntityTooLarge && w.Code != http.StatusBadRequest {
		t.Fatalf("body over 4 KB = %d, want refused", w.Code)
	}
}

func TestSignInRateLimit(t *testing.T) {
	e := newTestEnv(t)
	// Coolify's proxy appends the real address last; earlier hops are the client's.
	from := func(i int, addr string) map[string]string {
		return map[string]string{"X-Forwarded-For": "10.0.0." + string(rune('0'+i%10)) + ", " + addr}
	}
	for i := range 10 {
		if w := e.do("POST", "/v1/sessions", `{"github_token":"nope"}`, from(i, "203.0.113.7")); w.Code == http.StatusTooManyRequests {
			t.Fatalf("start %d refused", i+1)
		}
	}
	if w := e.do("POST", "/v1/sessions", `{"github_token":"nope"}`, from(10, "203.0.113.7")); w.Code != http.StatusTooManyRequests {
		t.Fatalf("11th start = %d, want 429", w.Code)
	}
	if w := e.do("POST", "/v1/sessions", `{"github_token":"nope"}`, from(0, "203.0.113.8")); w.Code == http.StatusTooManyRequests {
		t.Fatal("another address limited")
	}
	e.now = t0.Add(59 * time.Second)
	if w := e.do("POST", "/v1/sessions", `{"github_token":"nope"}`, from(0, "203.0.113.7")); w.Code != http.StatusTooManyRequests {
		t.Fatalf("within the minute = %d, want 429", w.Code)
	}
	e.now = t0.Add(time.Minute)
	if w := e.do("POST", "/v1/sessions", `{"github_token":"nope"}`, from(0, "203.0.113.7")); w.Code == http.StatusTooManyRequests {
		t.Fatal("still limited after the minute ended")
	}
}
