package main

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"testing"
	"time"
)

func bearer(token string) map[string]string {
	return map[string]string{"Authorization": "Bearer " + token}
}

func TestAuthenticatedRequestRenewsSession(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":3,"login":"me","avatar_url":"https://av/me"}`)
	s := e.signIn(t, "gho_a")
	at := t0.Add(60 * 24 * time.Hour)
	e.now = at
	w := e.do("GET", "/v1/me", "", bearer(s.Session))
	if w.Code != http.StatusOK {
		t.Fatalf("me = %d", w.Code)
	}
	var me accountJSON
	json.Unmarshal(w.Body.Bytes(), &me)
	if me.ID != s.Account.ID || me.Login != "me" || me.AvatarURL != "https://av/me" {
		t.Fatalf("me %+v", me)
	}
	var exp, seen time.Time
	e.srv.store.db.QueryRow(context.Background(), "select s.expires_at, a.last_seen from sessions s join accounts a on a.id = s.account_id").Scan(&exp, &seen)
	if !exp.Equal(at.Add(90*24*time.Hour)) || !seen.Equal(at) {
		t.Fatalf("expires %v (want %v), last_seen %v", exp, at.Add(90*24*time.Hour), seen)
	}
	// Renewed: still valid 89 days after the request, past the first expiry.
	e.now = at.Add(89 * 24 * time.Hour)
	if w := e.do("GET", "/v1/me", "", bearer(s.Session)); w.Code != http.StatusOK {
		t.Fatalf("after renewal = %d, want 200", w.Code)
	}
}

func TestMissingUnknownExpiredSessionIs401(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":3,"login":"me","avatar_url":"u"}`)
	s := e.signIn(t, "gho_a")
	routes := [][2]string{{"GET", "/v1/me"}, {"GET", "/v1/key"}, {"DELETE", "/v1/sessions/current"}}
	cases := map[string]map[string]string{
		"missing":   nil,
		"unknown":   bearer("bm90LWEtc2Vzc2lvbg"),
		"no scheme": {"Authorization": s.Session},
		"basic":     {"Authorization": "Basic " + s.Session},
	}
	for _, rt := range routes {
		for name, h := range cases {
			if w := e.do(rt[0], rt[1], "", h); w.Code != http.StatusUnauthorized {
				t.Fatalf("%s %s %s = %d, want 401", rt[0], rt[1], name, w.Code)
			}
		}
	}
	e.now = t0.Add(90*24*time.Hour + time.Second)
	for _, rt := range routes {
		if w := e.do(rt[0], rt[1], "", bearer(s.Session)); w.Code != http.StatusUnauthorized {
			t.Fatalf("%s %s expired = %d, want 401", rt[0], rt[1], w.Code)
		}
	}
}

func TestKeyCreatedOnceAndStable(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":3,"login":"me","avatar_url":"u"}`)
	first := e.signIn(t, "gho_a")
	key := func(session string) []byte {
		t.Helper()
		w := e.do("GET", "/v1/key", "", bearer(session))
		if w.Code != http.StatusOK {
			t.Fatalf("key = %d", w.Code)
		}
		var body struct {
			Key string `json:"key"`
		}
		json.Unmarshal(w.Body.Bytes(), &body)
		k, err := base64.StdEncoding.DecodeString(body.Key)
		if err != nil {
			t.Fatalf("key %q: %v", body.Key, err)
		}
		return k
	}
	k1 := key(first.Session)
	if len(k1) != 32 {
		t.Fatalf("key is %d bytes, want 32", len(k1))
	}
	if k2 := key(first.Session); string(k2) != string(k1) {
		t.Fatal("key changed on the second request")
	}
	// Another computer signing in to the same account gets the same key.
	other := e.signIn(t, "gho_a")
	if k3 := key(other.Session); string(k3) != string(k1) {
		t.Fatal("another session got another key")
	}
}

func TestSignOutDeletesSession(t *testing.T) {
	e := newTestEnv(t)
	e.gh.set("gho_a", `{"id":3,"login":"me","avatar_url":"u"}`)
	a := e.signIn(t, "gho_a")
	b := e.signIn(t, "gho_a")
	if w := e.do("DELETE", "/v1/sessions/current", "", bearer(a.Session)); w.Code != http.StatusNoContent {
		t.Fatalf("sign out = %d, want 204", w.Code)
	}
	if w := e.do("GET", "/v1/me", "", bearer(a.Session)); w.Code != http.StatusUnauthorized {
		t.Fatalf("signed-out session = %d, want 401", w.Code)
	}
	if w := e.do("GET", "/v1/me", "", bearer(b.Session)); w.Code != http.StatusOK {
		t.Fatalf("other session = %d, want 200", w.Code)
	}
	var n int
	e.srv.store.db.QueryRow(context.Background(), "select count(*) from sessions").Scan(&n)
	if n != 1 {
		t.Fatalf("%d sessions, want 1", n)
	}
}
