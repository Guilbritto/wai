package main

import (
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"net"
	"net/http"
	"strings"
	"sync"
	"time"
)

const (
	maxSessionBody = 4 << 10
	signInsPerMin  = 10
)

type accountJSON struct {
	ID        int64  `json:"id"`
	Login     string `json:"login"`
	AvatarURL string `json:"avatar_url"`
}

func toJSON(a Account) accountJSON {
	return accountJSON{ID: a.ID, Login: a.Login, AvatarURL: a.AvatarURL}
}

func writeJSON(w http.ResponseWriter, code int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(code)
	json.NewEncoder(w).Encode(v)
}

// createSession trades a GitHub token of the wai app for a wai session. The
// GitHub token is checked and dropped, never stored.
func (s *server) createSession(w http.ResponseWriter, r *http.Request) {
	if !s.limit.allow(clientAddr(r), s.now()) {
		http.Error(w, "too many sign-ins", http.StatusTooManyRequests)
		return
	}
	var body struct {
		GitHubToken string `json:"github_token"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, maxSessionBody)).Decode(&body); err != nil {
		var tooBig *http.MaxBytesError
		if errors.As(err, &tooBig) {
			http.Error(w, "body too large", http.StatusRequestEntityTooLarge)
			return
		}
		http.Error(w, "bad request", http.StatusBadRequest)
		return
	}
	if body.GitHubToken == "" {
		http.Error(w, "github_token required", http.StatusBadRequest)
		return
	}
	user, err := s.gh.checkToken(r.Context(), body.GitHubToken)
	if errors.Is(err, errNotOurToken) {
		http.Error(w, "not a wai token", http.StatusUnauthorized)
		return
	}
	if err != nil {
		s.logf("github token check failed: %v", err)
		http.Error(w, "GitHub unavailable", http.StatusBadGateway)
		return
	}
	now := s.now()
	a, err := s.store.upsertAccount(r.Context(), user, now)
	if err != nil {
		s.fail(w, err)
		return
	}
	raw := make([]byte, 32)
	if _, err := rand.Read(raw); err != nil {
		s.fail(w, err)
		return
	}
	token := base64.RawURLEncoding.EncodeToString(raw)
	if err := s.store.createSession(r.Context(), a.ID, token, now); err != nil {
		s.fail(w, err)
		return
	}
	writeJSON(w, http.StatusCreated, map[string]any{"session": token, "account": toJSON(a)})
}

// clientAddr is the last X-Forwarded-For hop: the one Coolify's proxy
// appends. Earlier hops come from the client and can be forged.
func clientAddr(r *http.Request) string {
	if xff := r.Header.Values("X-Forwarded-For"); len(xff) > 0 {
		hops := strings.Split(xff[len(xff)-1], ",")
		if last := strings.TrimSpace(hops[len(hops)-1]); last != "" {
			return last
		}
	}
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		return r.RemoteAddr
	}
	return host
}

// limiter allows signInsPerMin starts per address in a one-minute window
// that opens on the address's first start.
type limiter struct {
	mu      sync.Mutex
	windows map[string]*window
	pruned  time.Time
}

type window struct {
	start time.Time
	n     int
}

func (l *limiter) allow(addr string, now time.Time) bool {
	l.mu.Lock()
	defer l.mu.Unlock()
	if l.windows == nil {
		l.windows = map[string]*window{}
	}
	if now.Sub(l.pruned) >= time.Minute {
		for a, w := range l.windows {
			if now.Sub(w.start) >= time.Minute {
				delete(l.windows, a)
			}
		}
		l.pruned = now
	}
	w := l.windows[addr]
	if w == nil || now.Sub(w.start) >= time.Minute {
		w = &window{start: now}
		l.windows[addr] = w
	}
	w.n++
	return w.n <= signInsPerMin
}
