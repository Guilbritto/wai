package main

import (
	"bytes"
	"encoding/json"
	"log"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestPrivacyPageLanguages(t *testing.T) {
	h := (&server{cfg: Config{}}).handler()
	get := func(path, lang string) string {
		t.Helper()
		r := httptest.NewRequest("GET", path, nil)
		r.Header.Set("X-Forwarded-Proto", "https")
		if lang != "" {
			r.Header.Set("Accept-Language", lang)
		}
		w := serve(h, r)
		if w.Code != http.StatusOK || !strings.HasPrefix(w.Header().Get("Content-Type"), "text/html") {
			t.Fatalf("%s (%s) = %d %s", path, lang, w.Code, w.Header().Get("Content-Type"))
		}
		return w.Body.String()
	}
	isPT := func(body string) bool {
		return strings.Contains(body, `lang="pt-BR"`) && strings.Contains(body, "Privacidade")
	}
	isEN := func(body string) bool {
		return strings.Contains(body, `lang="en"`) && strings.Contains(body, "Privacy")
	}
	if b := get("/privacy", "pt-BR,pt;q=0.9,en;q=0.8"); !isPT(b) {
		t.Fatalf("Accept-Language pt-BR served:\n%s", b)
	}
	if b := get("/privacy", "en-US,en;q=0.9"); !isEN(b) {
		t.Fatalf("Accept-Language en served:\n%s", b)
	}
	if b := get("/privacy?lang=en", "pt-BR"); !isEN(b) {
		t.Fatal("?lang=en did not override Accept-Language")
	}
	if b := get("/privacy?lang=pt", "en"); !isPT(b) {
		t.Fatal("?lang=pt did not override Accept-Language")
	}
	if b := get("/privacy", ""); !isEN(b) {
		t.Fatal("no language: want English")
	}
	// Each version says what is kept, for how long, and how to delete it.
	pt, en := get("/privacy?lang=pt", ""), get("/privacy?lang=en", "")
	for _, want := range []string{"GitHub", "24 meses", "90 dias", "Excluir conta", "e-mail"} {
		if !strings.Contains(pt, want) {
			t.Errorf("pt page lacks %q", want)
		}
	}
	for _, want := range []string{"GitHub", "24 months", "90 days", "Delete account", "e-mail"} {
		if !strings.Contains(en, want) {
			t.Errorf("en page lacks %q", want)
		}
	}
}

func TestLogsHoldNoSecrets(t *testing.T) {
	e := newTestEnv(t)
	var buf bytes.Buffer
	e.srv.logger = log.New(&buf, "", 0)
	e.gh.set("gho_log_secret_token", `{"id":4,"login":"logger","avatar_url":"u"}`)

	s := e.signIn(t, "gho_log_secret_token")
	w := e.do("GET", "/v1/key", "", bearer(s.Session))
	var key struct {
		Key string `json:"key"`
	}
	json.Unmarshal(w.Body.Bytes(), &key)
	e.do("GET", "/v1/me", "", bearer(s.Session))
	e.do("GET", "/privacy?lang=en&code=oauth_code_123456", "", nil)
	e.do("POST", "/v1/sessions", `{"github_token":"gho_foreign_secret"}`, nil)
	e.do("DELETE", "/v1/sessions/current", "", bearer(s.Session))
	e.do("GET", "/v1/me", "", bearer(s.Session))

	logs := buf.String()
	if !strings.Contains(logs, "/v1/sessions") || !strings.Contains(logs, "/v1/key") {
		t.Fatalf("requests not logged:\n%s", logs)
	}
	for _, secret := range []string{"gho_log_secret_token", "gho_foreign_secret", s.Session, key.Key, "oauth_code_123456", "Bearer", "lang=en"} {
		if secret == "" {
			t.Fatal("empty secret in the test")
		}
		if strings.Contains(logs, secret) {
			t.Fatalf("logs hold %q:\n%s", secret, logs)
		}
	}
}
