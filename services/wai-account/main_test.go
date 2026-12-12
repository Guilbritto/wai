package main

import (
	"net/http"
	"net/http/httptest"
	"testing"
)

func serve(h http.Handler, r *http.Request) *httptest.ResponseRecorder {
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	return w
}

func TestHealthAndHTTPSOnly(t *testing.T) {
	h := (&server{cfg: Config{}}).handler()

	// Coolify's health check reaches the container directly, over plain HTTP.
	if w := serve(h, httptest.NewRequest("GET", "/health", nil)); w.Code != http.StatusOK {
		t.Fatalf("health = %d, want 200", w.Code)
	}

	plain := httptest.NewRequest("GET", "/privacy", nil)
	if w := serve(h, plain); w.Code != http.StatusForbidden {
		t.Fatalf("plain HTTP = %d, want 403", w.Code)
	}
	forged := httptest.NewRequest("GET", "/privacy", nil)
	forged.Header.Set("X-Forwarded-Proto", "http")
	if w := serve(h, forged); w.Code != http.StatusForbidden {
		t.Fatalf("X-Forwarded-Proto http = %d, want 403", w.Code)
	}

	https := httptest.NewRequest("GET", "/nothing-here", nil)
	https.Header.Set("X-Forwarded-Proto", "https")
	if w := serve(h, https); w.Code == http.StatusForbidden {
		t.Fatalf("HTTPS request refused")
	}

	dev := (&server{cfg: Config{Dev: true}}).handler()
	if w := serve(dev, httptest.NewRequest("GET", "/nothing-here", nil)); w.Code == http.StatusForbidden {
		t.Fatalf("DEV plain HTTP refused")
	}
}
