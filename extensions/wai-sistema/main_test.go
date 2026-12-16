package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"strings"
	"sync"
	"testing"
	"time"
)

func TestItem(t *testing.T) {
	cases := []struct {
		pct  float64
		text string
		tone any // nil: no tone key
	}{
		{0, "0%", nil}, {79.4, "79%", nil}, {79.5, "80%", "warning"},
		{89.4, "89%", "warning"}, {89.5, "90%", "danger"}, {100, "100%", "danger"},
	}
	for _, c := range cases {
		got := item("memory", "memory-stick", c.pct)
		if got["item"] != "memory" || got["icon"] != "memory-stick" || got["text"] != c.text {
			t.Errorf("item(%v) = %v, want text %q", c.pct, got, c.text)
		}
		if tone, ok := got["tone"]; ok != (c.tone != nil) || tone != c.tone {
			t.Errorf("item(%v) tone = %v (present %v), want %v", c.pct, tone, ok, c.tone)
		}
		for _, k := range []string{"card", "tooltip"} {
			if _, ok := got[k]; ok {
				t.Errorf("item(%v) has %q", c.pct, k)
			}
		}
	}
}

// lines is the extension's stdout: it hands each complete line to the test, in order.
type lines struct {
	mu  sync.Mutex
	buf bytes.Buffer
	ch  chan string
}

func (l *lines) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	l.buf.Write(p)
	for {
		s := l.buf.String()
		i := strings.IndexByte(s, '\n')
		if i < 0 {
			return len(p), nil
		}
		l.ch <- s[:i]
		l.buf.Next(i + 1)
	}
}

func (l *lines) next(t *testing.T) map[string]any {
	t.Helper()
	select {
	case s := <-l.ch:
		var m map[string]any
		if err := json.Unmarshal([]byte(s), &m); err != nil {
			t.Fatalf("not JSON: %q", s)
		}
		return m
	case <-time.After(5 * time.Second):
		t.Fatal("timed out waiting for a line")
		return nil
	}
}

// response skips item updates and returns the next response.
func (l *lines) response(t *testing.T) map[string]any {
	t.Helper()
	for {
		if m := l.next(t); m["method"] == nil {
			return m
		}
	}
}

func TestServe(t *testing.T) {
	in, feed := io.Pipe()
	out := &lines{ch: make(chan string, 256)}
	var calls int
	sample := func() (float64, float64, error) {
		calls++
		if calls == 1 {
			return 0, 0, errors.New("first read fails")
		}
		return 23.4, 71.6, nil
	}
	done := make(chan struct{})
	go func() {
		serve(in, out, sample, 10*time.Millisecond)
		close(done)
	}()
	send := func(s string) {
		if _, err := io.WriteString(feed, s+"\n"); err != nil {
			t.Fatal(err)
		}
	}

	send(`{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}`)
	if m := out.next(t); m["id"] != 0.0 || m["error"] != nil {
		t.Fatalf("initialize answer = %v", m)
	} else if r, ok := m["result"].(map[string]any); !ok || len(r) != 0 {
		t.Fatalf("initialize result = %v, want {}", m["result"])
	}

	// The failed first sample sends nothing, so the first updates carry the second one.
	for _, want := range []map[string]any{item("cpu", "cpu", 23.4), item("memory", "memory-stick", 71.6)} {
		m := out.next(t)
		if m["method"] != "item/update" {
			t.Fatalf("got %v, want an item/update", m)
		}
		got, _ := json.Marshal(m["params"])
		exp, _ := json.Marshal(want)
		if string(got) != string(exp) {
			t.Fatalf("params = %s, want %s", got, exp)
		}
	}

	send(`{"jsonrpc":"2.0","id":7,"method":"item/action","params":{"item":"cpu"}}`)
	if m := out.response(t); m["id"] != 7.0 || m["result"] != nil || m["error"] != nil {
		t.Fatalf("item/action answer = %v, want result null", m)
	} else if _, ok := m["result"]; !ok {
		t.Fatalf("item/action answer has no result: %v", m)
	}

	send(`{"jsonrpc":"2.0","id":8,"method":"nope"}`)
	if m := out.response(t); m["id"] != 8.0 {
		t.Fatalf("unknown method answer = %v", m)
	} else if e, _ := m["error"].(map[string]any); e["code"] != -32601.0 {
		t.Fatalf("unknown method error = %v, want -32601", m["error"])
	}

	feed.Close()
	select {
	case <-done:
	case <-time.After(time.Second):
		t.Fatal("serve did not return after stdin closed")
	}
}
