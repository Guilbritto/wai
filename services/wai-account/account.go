package main

import (
	"context"
	"net/http"
	"time"
)

// deleteAccount removes the account, its key and all its sessions (DEL-03).
func (s *server) deleteAccount(w http.ResponseWriter, r *http.Request, a Account, _ string) {
	if err := s.store.deleteAccount(r.Context(), a.ID); err != nil {
		s.fail(w, err)
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

// purgeLoop deletes inactive accounts and expired sessions now and then
// every interval, until ctx ends.
func (s *server) purgeLoop(ctx context.Context, every time.Duration) {
	t := time.NewTicker(every)
	defer t.Stop()
	for {
		if err := s.store.purge(ctx, s.now()); err != nil && ctx.Err() == nil {
			s.logf("purge failed: %v", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
	}
}
