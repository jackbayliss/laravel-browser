package browser_test

import (
	"context"
	"errors"
	"html"
	"os"
	"strconv"
	"testing"

	laravel "go.laravel.com"
	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/laraveltest"
	"go.laravel.com/routing"
	"go.laravel.com/schema"
	"go.laravel.com/web"
)

// The application the tests open: a real Laravel app with sessions, users, and a database.

type User struct {
	ID            int64
	Name          string
	Email         string
	Password      string
	RememberToken *string
}

func (u User) AuthIdentifier() string    { return strconv.FormatInt(u.ID, 10) }
func (u User) AuthPassword() string      { return u.Password }
func (u User) AuthRememberToken() string { return "" }

var migrations = []db.Migration{{Name: "2026_01_01_000000_create_tables", Run: func(ctx context.Context) error {
	if err := schema.Create(ctx, "users", func(table *schema.Blueprint) {
		table.ID()
		table.String("name")
		table.String("email").Unique()
		table.String("password")
		table.RememberToken()
	}); err != nil {
		return err
	}

	return schema.Create(ctx, "notes", func(table *schema.Blueprint) {
		table.ID()
		table.String("body")
	})
}}}

func page(title, body string) *web.Response {
	return web.HTML(`<!DOCTYPE html><html lang="en"><head><title>` + title + `</title></head><body>` + body + `</body></html>`)
}

func routes(route *routing.Router, _ *config.Config) {
	route.Get("/", func(r *web.Request) *web.Response {
		return page("Home", `<h1>Welcome</h1>`)
	})

	for path, file := range map[string]string{
		"/pages/coverage": "coverage", "/pages/settings": "settings", "/pages/frame": "frame", "/pages/accessible": "accessible", "/pages/fields": "fields", "/pages/clicks": "clicks", "/pages/second": "second", "/pages/app": "app", "/pages/app/about": "app",
	} {
		route.Get(path, func(*web.Request) *web.Response {
			contents, err := os.ReadFile("../fixtures/" + file + ".html")
			if err != nil {
				return web.Fail(err)
			}

			return web.HTML(string(contents))
		})
	}

	route.Get("/register", func(r *web.Request) *web.Response {
		old, _ := r.Session().Get("error").(string)

		return page("Register", `<p role="alert">`+html.EscapeString(old)+`</p><form method="post" action="/register">
			<label>Name <input name="name"></label><label>Email <input name="email"></label>
			<label>Password <input name="password" type="password"></label><button>Sign up</button></form>`)
	})
	route.Post("/register", func(r *web.Request) *web.Response {
		var input struct {
			Name     string `json:"name"`
			Email    string `json:"email"`
			Password string `json:"password"`
		}
		if err := r.BindInto(&input); err != nil {
			return web.Fail(err)
		}
		if input.Name == "" {
			r.Session().Flash("error", "The name field is required.")
			return web.Redirect("/register")
		}
		id, err := db.Table("users").InsertGetID(r.Context(), db.Values{"name": input.Name, "email": input.Email, "password": input.Password})
		if err != nil {
			return web.Fail(err)
		}
		if err := auth.Login(r, &User{ID: id, Name: input.Name, Email: input.Email, Password: input.Password}, false); err != nil {
			return web.Fail(err)
		}

		return web.Redirect("/dashboard")
	})
	route.Get("/dashboard", func(r *web.Request) *web.Response {
		user := auth.User[User](r.Context())
		if user == nil {
			return web.Redirect("/register")
		}

		return page("Dashboard", `<h1>Hello, `+html.EscapeString(user.Name)+`</h1>
			<form method="post" action="/logout"><button>Log out</button></form>`)
	})
	route.Post("/logout", func(r *web.Request) *web.Response {
		if err := auth.Logout(r); err != nil {
			return web.Fail(err)
		}

		return web.Redirect("/")
	})
	route.Get("/invitations/{invitation}", func(r *web.Request) *web.Response {
		return page("Invitation", `<h1>Invitation `+html.EscapeString(r.PathValue("invitation"))+`</h1>`)
	}).Name("invitations.show")
	route.Get("/invitations/{invitation}/accept", func(r *web.Request) *web.Response {
		if !r.HasValidSignature() {
			return page("Invitation", `<h1>This link isn't valid</h1>`)
		}

		return web.RedirectRoute("invitations.show", "invitation", r.PathValue("invitation"))
	}).Name("invitations.accept")
	route.Get("/headers", func(r *web.Request) *web.Response {
		return page("Headers", `<p id="agent">`+html.EscapeString(r.Header.Get("User-Agent"))+`</p><p id="language">`+html.EscapeString(r.Header.Get("Accept-Language"))+`</p>`)
	})
	route.Get("/broken", func(*web.Request) *web.Response {
		return web.Fail(errors.New("the printer is on fire"))
	})
	route.Get("/ip", func(r *web.Request) *web.Response {
		return page("IP", r.Header.Get("X-Team"))
	})
}

func api(route *routing.Router, _ *config.Config) {
	route.Get("/notes", func(r *web.Request) *web.Response {
		rows, err := db.Table("notes").OrderBy("id").Pluck[string](r.Context(), "body")
		if err != nil {
			return web.Fail(err)
		}
		if rows == nil {
			rows = []string{}
		}

		return web.JSON(rows)
	})
	route.Post("/notes", func(r *web.Request) *web.Response {
		var input struct {
			Note string `json:"note"`
		}
		if err := r.BindInto(&input); err != nil {
			return web.Fail(err)
		}
		if err := db.Table("notes").Insert(r.Context(), db.Values{"body": input.Note}); err != nil {
			return web.Fail(err)
		}

		return web.NoContent()
	})
}

func newClient(t testing.TB, with ...laraveltest.Option) *laraveltest.Client {
	with = append([]laraveltest.Option{
		laraveltest.Env(map[string]string{"DATABASE_URL": "sqlite://" + t.TempDir() + "/test.sqlite"}),
		laraveltest.RefreshDatabase,
	}, with...)

	return laraveltest.New(t, laravel.Options{
		Drivers:    []db.Driver{sqlite.Driver},
		Migrations: migrations,
		Routes:     laravel.Routes{Web: routes, API: api},
		Middleware: func(m *laravel.Middleware, _ *config.Config) { m.Web.Append(auth.Session[User]{}) },
	}, with...)
}
