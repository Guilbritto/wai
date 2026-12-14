// Command wai-account is the wai account server: it holds accounts, wai
// sessions and per-account sync keys, and checks GitHub tokens.
package main

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"
)

func main() {
	cfg, err := loadConfig(os.Getenv)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	if err := run(ctx, cfg); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

// run serves until ctx ends, then lets running requests finish.
func run(ctx context.Context, cfg Config) error {
	st, err := openStore(ctx, cfg.DatabaseURL)
	if err != nil {
		return err
	}
	defer st.close()
	srv := newServer(cfg, st, newGitHub(cfg.GitHubAPI, cfg.ClientID, cfg.ClientSecret))
	ln, err := net.Listen("tcp", ":"+cfg.Port)
	if err != nil {
		return err
	}
	log.Printf("listening on %s", ln.Addr())
	go srv.purgeLoop(ctx, 24*time.Hour)
	hs := &http.Server{Handler: srv.handler(), ReadHeaderTimeout: 10 * time.Second}
	go func() {
		<-ctx.Done()
		sctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		hs.Shutdown(sctx)
	}()
	if err := hs.Serve(ln); !errors.Is(err, http.ErrServerClosed) {
		return err
	}
	return nil
}

type server struct {
	cfg    Config
	store  *store
	gh     *github
	limit  limiter
	now    func() time.Time
	logger *log.Logger
}

func newServer(cfg Config, st *store, gh *github) *server {
	return &server{cfg: cfg, store: st, gh: gh, now: time.Now, logger: log.Default()}
}

func (s *server) logf(format string, args ...any) {
	if s.logger != nil {
		s.logger.Printf(format, args...)
	}
}

// fail answers 500 for an unexpected store error.
func (s *server) fail(w http.ResponseWriter, err error) {
	s.logf("internal error: %v", err)
	http.Error(w, "internal error", http.StatusInternalServerError)
}

func (s *server) handler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /health", func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
	})
	mux.HandleFunc("POST /v1/sessions", s.createSession)
	mux.HandleFunc("GET /v1/me", s.authed(s.me))
	mux.HandleFunc("DELETE /v1/sessions/current", s.authed(s.signOut))
	mux.HandleFunc("GET /v1/key", s.authed(s.key))
	mux.HandleFunc("DELETE /v1/account", s.authed(s.deleteAccount))
	mux.HandleFunc("GET /privacy", s.privacy)
	return s.logRequests(s.httpsOnly(mux))
}

// httpsOnly refuses requests the proxy did not receive over HTTPS. /health
// is exempt: Coolify's check reaches the container directly.
func (s *server) httpsOnly(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if !s.cfg.Dev && r.URL.Path != "/health" && r.Header.Get("X-Forwarded-Proto") != "https" {
			http.Error(w, "HTTPS required", http.StatusForbidden)
			return
		}
		next.ServeHTTP(w, r)
	})
}
