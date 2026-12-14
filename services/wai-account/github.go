package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"time"
)

var errNotOurToken = errors.New("token does not belong to the wai app")

type github struct {
	api, clientID, clientSecret string
	client                      *http.Client
}

func newGitHub(api, clientID, clientSecret string) *github {
	return &github{api: api, clientID: clientID, clientSecret: clientSecret, client: &http.Client{Timeout: 10 * time.Second}}
}

// checkToken asks GitHub whether token was issued to this OAuth app and
// returns its owner. The token travels only in the request body.
func (g *github) checkToken(ctx context.Context, token string) (GitHubUser, error) {
	body, _ := json.Marshal(map[string]string{"access_token": token})
	req, err := http.NewRequestWithContext(ctx, "POST", g.api+"/applications/"+url.PathEscape(g.clientID)+"/token", bytes.NewReader(body))
	if err != nil {
		return GitHubUser{}, err
	}
	req.SetBasicAuth(g.clientID, g.clientSecret)
	req.Header.Set("Accept", "application/vnd.github+json")
	req.Header.Set("Content-Type", "application/json")
	resp, err := g.client.Do(req)
	if err != nil {
		return GitHubUser{}, err
	}
	defer resp.Body.Close()
	switch resp.StatusCode {
	case http.StatusOK:
	case http.StatusNotFound:
		return GitHubUser{}, errNotOurToken
	default:
		return GitHubUser{}, fmt.Errorf("github token check: status %d", resp.StatusCode)
	}
	var out struct {
		User GitHubUser `json:"user"`
	}
	if err := json.NewDecoder(io.LimitReader(resp.Body, 1<<20)).Decode(&out); err != nil {
		return GitHubUser{}, err
	}
	if out.User.ID == 0 {
		return GitHubUser{}, errors.New("github token check: no user")
	}
	return out.User, nil
}
