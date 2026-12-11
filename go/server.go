package browser

import (
	"context"
	"io"
	"net"
	"net/http"
	"strings"
	"sync"
	"testing"
	"time"

	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"
)

// How long a finished test waits for the page's last requests, such as a save it didn't wait for.
const grace = 2 * time.Second

// A server puts the test's own application on a port, so the browser and the test share one
// database transaction, clock, and set of fakes. Requests go through the test's client, so the
// user it acts as, and its cookies, are the browser's too.
type server struct {
	url    string
	client *webtest.Client

	mu     sync.Mutex
	errors []string
}

func serve(t testing.TB, client *laraveltest.Client) *server {
	t.Helper()

	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("browser: the application couldn't be served: %v", err)
	}

	s := &server{url: "http://" + listener.Addr().String(), client: client.Client.WithoutRedirects()}
	stopping, stop := context.WithCancel(context.Background())
	server := &http.Server{Handler: s.handler(stopping)}
	go server.Serve(listener)

	// Cleanups run last first, so this one finishes before the application closes.
	t.Cleanup(func() {
		ctx, cancel := context.WithTimeout(context.Background(), grace)
		defer cancel()
		if server.Shutdown(ctx) != nil {
			stop()
			ctx, cancel := context.WithTimeout(context.Background(), grace)
			defer cancel()
			server.Shutdown(ctx)
		}
		stop()
		server.Close()
	})

	return s
}

func (s *server) handler(stopping context.Context) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		// A browser drops requests when it leaves a page. Cancelling them would break the
		// database transaction that the rest of the test is using, so they run to the end.
		ctx, cancel := context.WithCancel(context.WithoutCancel(r.Context()))
		defer cancel()
		defer context.AfterFunc(stopping, cancel)()

		res := s.client.Do(r.WithContext(ctx))
		s.remember(r, res)

		for key, values := range res.Header {
			w.Header()[key] = values
		}
		w.WriteHeader(res.Status)
		io.WriteString(w, res.Body)
	})
}

// remember keeps what went wrong on the server, to show beside a step that fails because of it.
func (s *server) remember(r *http.Request, res *webtest.Response) {
	if res.Status < http.StatusInternalServerError {
		return
	}

	reason := http.StatusText(res.Status)
	if res.Cause != nil {
		reason = strings.TrimSpace(res.Cause.Error())
	}

	s.mu.Lock()
	defer s.mu.Unlock()
	s.errors = append(s.errors, r.Method+" "+r.URL.Path+": "+reason)
}

func (s *server) problems() []string {
	s.mu.Lock()
	defer s.mu.Unlock()

	return append([]string(nil), s.errors...)
}
