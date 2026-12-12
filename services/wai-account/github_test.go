package main

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

const ghToken = "gho_secret_token_value"

func TestCheckTokenReturnsUser(t *testing.T) {
	fake := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Method != "POST" || r.URL.Path != "/applications/Iv1.abc/token" {
			t.Errorf("request %s %s", r.Method, r.URL.Path)
		}
		if id, secret, ok := r.BasicAuth(); !ok || id != "Iv1.abc" || secret != "app-secret" {
			t.Errorf("basic auth %q %q %v", id, secret, ok)
		}
		if strings.Contains(r.URL.String(), ghToken) {
			t.Errorf("token in URL %s", r.URL)
		}
		for k, v := range r.Header {
			if strings.Contains(strings.Join(v, " "), ghToken) {
				t.Errorf("token in header %s", k)
			}
		}
		var body struct {
			AccessToken string `json:"access_token"`
		}
		data, _ := io.ReadAll(r.Body)
		if err := json.Unmarshal(data, &body); err != nil || body.AccessToken != ghToken {
			t.Errorf("body %s", data)
		}
		w.Write([]byte(`{"token":"x","user":{"id":583231,"login":"octocat","avatar_url":"https://avatars.githubusercontent.com/u/583231","email":"o@x"}}`))
	}))
	defer fake.Close()
	gh := newGitHub(fake.URL, "Iv1.abc", "app-secret")
	u, err := gh.checkToken(context.Background(), ghToken)
	if err != nil {
		t.Fatal(err)
	}
	want := GitHubUser{ID: 583231, Login: "octocat", AvatarURL: "https://avatars.githubusercontent.com/u/583231"}
	if u != want {
		t.Fatalf("user %+v, want %+v", u, want)
	}
}

func TestCheckTokenForeignIsNotOurToken(t *testing.T) {
	fake := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusNotFound)
	}))
	defer fake.Close()
	_, err := newGitHub(fake.URL, "Iv1.abc", "s").checkToken(context.Background(), ghToken)
	if !errors.Is(err, errNotOurToken) {
		t.Fatalf("err = %v, want errNotOurToken", err)
	}
}

func TestCheckTokenOtherStatusIsError(t *testing.T) {
	fake := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusInternalServerError)
	}))
	defer fake.Close()
	_, err := newGitHub(fake.URL, "Iv1.abc", "s").checkToken(context.Background(), ghToken)
	if err == nil || errors.Is(err, errNotOurToken) {
		t.Fatalf("err = %v, want a non-errNotOurToken error", err)
	}
}
