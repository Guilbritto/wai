package main

import (
	"html/template"
	"net/http"
	"strings"
	"time"
)

type notice struct {
	Lang, Title  string
	Sections     []section
	DeleteAction string
}

type section struct{ Heading, Body string }

var notices = map[string]notice{
	"pt": {
		Lang:  "pt-BR",
		Title: "Privacidade da conta wai",
		Sections: []section{
			{"O que guardamos", "Quando você entra com o GitHub, o servidor de contas do wai guarda só o seu id numérico do GitHub, o seu login, o endereço da sua foto de perfil, a data de criação da conta, a data do último acesso, uma chave de criptografia aleatória e o hash SHA-256 de cada sessão do wai. Não guardamos o seu e-mail, o token do GitHub nem o conteúdo sincronizado."},
			{"Por quê", "A conta liga os seus computadores. A chave cifra os dados das extensões no seu computador antes de irem para um gist secreto na sua conta do GitHub; sem ela, esses dados não podem ser lidos. As configurações do wai ficam nesse gist sem cifra: quem tiver o endereço do gist consegue lê-las."},
			{"Por quanto tempo", "Cada sessão vale 90 dias a partir do último uso. Uma conta sem nenhum acesso por 24 meses é apagada com a chave e as sessões."},
			{"Como apagar", "No wai, abra Configurações > Conta e use Excluir conta. Isso apaga a conta, a chave e as sessões do servidor e o gist wai-sync do GitHub. Os arquivos no seu computador continuam lá."},
		},
	},
	"en": {
		Lang:  "en",
		Title: "wai account Privacy",
		Sections: []section{
			{"What we keep", "When you sign in with GitHub, the wai account server keeps only your numeric GitHub id, your login, your avatar URL, the account's creation date, the date of its last request, a random encryption key and the SHA-256 hash of each wai session. We keep no e-mail, no GitHub token and none of the synced content."},
			{"Why", "The account ties your computers together. The key encrypts extension data on your computer before it goes to a secret gist in your GitHub account; without it, that data cannot be read. wai's settings sit in that gist unencrypted: anyone with the gist's address can read them."},
			{"For how long", "Each session lasts 90 days from its last use. An account with no request for 24 months is deleted with its key and sessions."},
			{"How to delete", "In wai, open Settings > Account and use Delete account. It deletes the account, key and sessions from the server and the wai-sync gist from GitHub. Files on your computer stay."},
		},
	},
}

var privacyPage = template.Must(template.New("privacy").Parse(`<!doctype html>
<html lang="{{.Lang}}">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{{.Title}}</title></head>
<body style="font-family: system-ui, sans-serif; max-width: 40rem; margin: 2rem auto; padding: 0 1rem; line-height: 1.5">
<h1>{{.Title}}</h1>
{{range .Sections}}<h2>{{.Heading}}</h2>
<p>{{.Body}}</p>
{{end}}<p><a href="?lang=pt">Português</a> · <a href="?lang=en">English</a></p>
</body>
</html>
`))

// privacy serves the notice in Portuguese or English: ?lang= first, then
// Accept-Language, English by default.
func (s *server) privacy(w http.ResponseWriter, r *http.Request) {
	lang := r.URL.Query().Get("lang")
	if _, ok := notices[lang]; !ok {
		lang = "en"
		if strings.HasPrefix(strings.ToLower(strings.TrimSpace(r.Header.Get("Accept-Language"))), "pt") {
			lang = "pt"
		}
	}
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	privacyPage.Execute(w, notices[lang])
}

type statusWriter struct {
	http.ResponseWriter
	code int
}

func (w *statusWriter) WriteHeader(code int) {
	w.code = code
	w.ResponseWriter.WriteHeader(code)
}

// logRequests writes one line per request: method, path, status, duration.
// Never headers, bodies or query strings (SRV-11).
func (s *server) logRequests(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		start := time.Now()
		sw := &statusWriter{ResponseWriter: w, code: http.StatusOK}
		next.ServeHTTP(sw, r)
		s.logf("%s %s %d %s", r.Method, r.URL.Path, sw.code, time.Since(start).Round(time.Millisecond))
	})
}
