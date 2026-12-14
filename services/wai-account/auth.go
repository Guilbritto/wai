package main

import (
	"encoding/base64"
	"errors"
	"net/http"
	"strings"
)

type authedHandler func(w http.ResponseWriter, r *http.Request, a Account, token string)

// authed runs h for a live session, renewing it (SRV-05); anything else is 401.
func (s *server) authed(h authedHandler) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		token, ok := strings.CutPrefix(r.Header.Get("Authorization"), "Bearer ")
		if !ok || token == "" {
			http.Error(w, "session required", http.StatusUnauthorized)
			return
		}
		a, err := s.store.sessionAccount(r.Context(), token, s.now())
		if errors.Is(err, errNoSession) {
			http.Error(w, "session required", http.StatusUnauthorized)
			return
		}
		if err != nil {
			s.fail(w, err)
			return
		}
		h(w, r, a, token)
	}
}

func (s *server) me(w http.ResponseWriter, r *http.Request, a Account, _ string) {
	writeJSON(w, http.StatusOK, toJSON(a))
}

func (s *server) signOut(w http.ResponseWriter, r *http.Request, _ Account, token string) {
	if err := s.store.deleteSession(r.Context(), token); err != nil {
		s.fail(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *server) key(w http.ResponseWriter, r *http.Request, a Account, _ string) {
	k, err := s.store.key(r.Context(), a.ID)
	if err != nil {
		s.fail(w, err)
		return
	}
	writeJSON(w, http.StatusOK, map[string]string{"key": base64.StdEncoding.EncodeToString(k)})
}
