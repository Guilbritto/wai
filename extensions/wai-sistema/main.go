// wai-sistema: a wai extension (line-delimited JSON-RPC 2.0 on stdio) with two bottom-bar items,
// the computer's CPU and memory use, each an icon and a percentage.
package main

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"math"
	"os"
	"sync"
	"time"

	"github.com/shirou/gopsutil/v4/cpu"
	"github.com/shirou/gopsutil/v4/mem"
)

type node = map[string]any

type sampler func() (cpu, mem float64, err error)

// item is one item/update's params: the rounded percentage, amber from 80% and red from 90%. The
// tone follows the rounded value, so the text and the colour agree.
func item(id, icon string, pct float64) node {
	n := math.Round(pct)
	it := node{"item": id, "icon": icon, "text": fmt.Sprintf("%.0f%%", n)}
	switch {
	case n >= 90:
		it["tone"] = "danger"
	case n >= 80:
		it["tone"] = "warning"
	}
	return it
}

// serve answers wai on in/out and, after initialize, sends both items every tick. A failed sample
// sends nothing, so wai keeps the last values drawn. It returns when in ends (wai stopped us).
func serve(in io.Reader, out io.Writer, sample sampler, every time.Duration) {
	var mu sync.Mutex // the ticker and the reader both write
	write := func(v node) {
		b, _ := json.Marshal(v)
		mu.Lock()
		defer mu.Unlock()
		out.Write(append(b, '\n'))
	}
	stop := make(chan struct{})
	defer close(stop)
	tick := func() {
		t := time.NewTicker(every)
		defer t.Stop()
		for {
			select {
			case <-stop:
				return
			case <-t.C:
			}
			c, m, err := sample()
			if err != nil {
				log.Printf("wai-sistema: %v", err)
				continue
			}
			write(node{"jsonrpc": "2.0", "method": "item/update", "params": item("cpu", "cpu", c)})
			write(node{"jsonrpc": "2.0", "method": "item/update", "params": item("memory", "memory-stick", m)})
		}
	}

	started := false
	r := bufio.NewReaderSize(in, 1<<20)
	for {
		line, err := r.ReadBytes('\n')
		var m struct {
			ID     json.RawMessage `json:"id"`
			Method string          `json:"method"`
		}
		if len(line) > 0 && json.Unmarshal(line, &m) == nil && m.Method != "" {
			switch {
			case m.Method == "initialize":
				write(node{"jsonrpc": "2.0", "id": m.ID, "result": node{}})
				if !started {
					started = true
					go tick()
				}
			case m.ID == nil: // a notification: nothing to answer
			case m.Method == "item/action":
				write(node{"jsonrpc": "2.0", "id": m.ID, "result": nil})
			default:
				write(node{"jsonrpc": "2.0", "id": m.ID, "error": node{"code": -32601, "message": "Method not found: " + m.Method}})
			}
		}
		if err != nil {
			return
		}
	}
}

func sampleSystem() (float64, float64, error) {
	c, err := cpu.Percent(0, false)
	if err != nil {
		return 0, 0, err
	}
	if len(c) == 0 {
		return 0, 0, errors.New("no CPU reading")
	}
	v, err := mem.VirtualMemory()
	if err != nil {
		return 0, 0, err
	}
	return c[0], v.UsedPercent, nil
}

func main() {
	log.SetFlags(0)
	// Percent(0) compares with the previous call, so the first tick shows a real 2 s reading.
	cpu.Percent(0, false)
	serve(os.Stdin, os.Stdout, sampleSystem, 2*time.Second)
}
