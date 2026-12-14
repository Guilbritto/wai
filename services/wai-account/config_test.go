package main

import (
	"strings"
	"testing"
)

func env(m map[string]string) func(string) string {
	return func(k string) string { return m[k] }
}

func fullEnv() map[string]string {
	return map[string]string{
		"DATABASE_URL":         "postgres://u:p@db/wai",
		"GITHUB_CLIENT_ID":     "Iv1.abc",
		"GITHUB_CLIENT_SECRET": "secret",
		"PUBLIC_URL":           "https://account.example.com",
	}
}

func TestConfigRequiresSecrets(t *testing.T) {
	for _, key := range []string{"DATABASE_URL", "GITHUB_CLIENT_ID", "GITHUB_CLIENT_SECRET", "PUBLIC_URL"} {
		m := fullEnv()
		delete(m, key)
		_, err := loadConfig(env(m))
		if err == nil || !strings.Contains(err.Error(), key) {
			t.Fatalf("without %s: err = %v, want it to name %s", key, err, key)
		}
	}
	c, err := loadConfig(env(fullEnv()))
	if err != nil {
		t.Fatal(err)
	}
	if c.GitHubAPI != "https://api.github.com" || c.Port != "8080" || c.Dev {
		t.Fatalf("defaults: %+v", c)
	}
	m := fullEnv()
	m["GITHUB_API_URL"] = "http://127.0.0.1:9/"
	m["PORT"] = "9000"
	m["DEV"] = "1"
	c, err = loadConfig(env(m))
	if err != nil {
		t.Fatal(err)
	}
	if c.GitHubAPI != "http://127.0.0.1:9" || c.Port != "9000" || !c.Dev {
		t.Fatalf("overrides: %+v", c)
	}
}
