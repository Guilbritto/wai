package main

import (
	"fmt"
	"strings"
)

// Config comes from the environment Coolify sets.
type Config struct {
	DatabaseURL  string
	ClientID     string
	ClientSecret string
	PublicURL    string
	GitHubAPI    string
	Port         string
	// Dev accepts plain HTTP, for a local run without the proxy.
	Dev bool
}

func loadConfig(getenv func(string) string) (Config, error) {
	c := Config{
		DatabaseURL:  getenv("DATABASE_URL"),
		ClientID:     getenv("GITHUB_CLIENT_ID"),
		ClientSecret: getenv("GITHUB_CLIENT_SECRET"),
		PublicURL:    strings.TrimRight(getenv("PUBLIC_URL"), "/"),
		GitHubAPI:    strings.TrimRight(getenv("GITHUB_API_URL"), "/"),
		Port:         getenv("PORT"),
		Dev:          getenv("DEV") == "1",
	}
	for _, req := range []struct{ name, value string }{
		{"DATABASE_URL", c.DatabaseURL},
		{"GITHUB_CLIENT_ID", c.ClientID},
		{"GITHUB_CLIENT_SECRET", c.ClientSecret},
		{"PUBLIC_URL", c.PublicURL},
	} {
		if req.value == "" {
			return Config{}, fmt.Errorf("%s is required", req.name)
		}
	}
	if c.GitHubAPI == "" {
		c.GitHubAPI = "https://api.github.com"
	}
	if c.Port == "" {
		c.Port = "8080"
	}
	return c, nil
}
