package browser

import (
	"encoding/json"
	"slices"
	"testing"

	"go.laravel.com/laraveltest"
)

// Open is a browser that hasn't visited anything yet, so it can be set up before the first page:
//
//	browser.Open(t, client).Locale("da-DK").On(browser.IPhone15).Visit("/")
func Open(t testing.TB, client *laraveltest.Client) *Page {
	t.Helper()

	tab, err := open(timeout)
	if err != nil {
		t.Fatalf("browser: %v", err)
	}
	// The page closes before the server does, so its open requests don't hold the server up.
	server := serve(t, client)
	t.Cleanup(func() { tab.conn.Close() })

	return &Page{t: t, server: server, tab: tab, logs: &[]logEntry{}, emulated: &emulated{}}
}

// What's been changed about the browser that later changes need to know.
type emulated struct {
	userAgent string
	locale    string
	modifiers int // The keys being held, as Chrome counts them.
}

// Device is a phone or tablet to show the page as.
type Device struct {
	Width, Height int
	Scale         float64
	UserAgent     string
}

const (
	iPhone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"
	iPad   = "Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"
	pixel  = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36"
)

// The devices that On knows.
var (
	IPhoneSE = Device{375, 667, 2, iPhone}
	IPhone15 = Device{393, 852, 3, iPhone}
	Pixel8   = Device{412, 915, 2.625, pixel}
	IPadPro  = Device{1024, 1366, 2, iPad}
)

// On shows the page as a phone or tablet would: its size, touch screen, and user agent.
func (p *Page) On(device Device) *Page {
	p.t.Helper()

	what := "use the device"
	p.cdp(what, "Emulation.setDeviceMetricsOverride", map[string]any{
		"width": device.Width, "height": device.Height, "deviceScaleFactor": device.Scale, "mobile": true,
	})
	p.cdp(what, "Emulation.setTouchEmulationEnabled", map[string]any{"enabled": true})

	return p.UserAgent(device.UserAgent)
}

// UserAgent changes what the browser says it is.
func (p *Page) UserAgent(userAgent string) *Page {
	p.t.Helper()
	p.emulated.userAgent = userAgent

	return p.identify("change the user agent")
}

// Locale changes the browser's language and region, such as "da-DK".
func (p *Page) Locale(locale string) *Page {
	p.t.Helper()
	p.emulated.locale = locale

	what := "use the locale " + quote(locale)
	p.cdp(what, "Emulation.setLocaleOverride", map[string]any{})
	p.cdp(what, "Emulation.setLocaleOverride", map[string]any{"locale": locale})

	return p.identify(what)
}

// identify sends the user agent and language together, as Chrome takes them.
func (p *Page) identify(what string) *Page {
	p.t.Helper()

	userAgent := p.emulated.userAgent
	if userAgent == "" {
		userAgent, _ = p.Script("navigator.userAgent").(string)
	}
	override := map[string]any{"userAgent": userAgent}
	if p.emulated.locale != "" {
		override["acceptLanguage"] = p.emulated.locale
	}
	p.cdp(what, "Emulation.setUserAgentOverride", override)

	return p
}

// Timezone changes the browser's time zone, such as "Europe/Copenhagen".
func (p *Page) Timezone(timezone string) *Page {
	p.t.Helper()
	p.cdp("use the time zone "+quote(timezone), "Emulation.setTimezoneOverride", map[string]any{"timezoneId": timezone})

	return p
}

// Geolocation puts the browser somewhere, and lets the page ask where it is.
func (p *Page) Geolocation(latitude, longitude float64) *Page {
	p.t.Helper()

	what := "set the location"
	p.do(what, "grantPermissions", map[string]any{"permissions": []string{"geolocation"}})
	p.cdp(what, "Emulation.setGeolocationOverride", map[string]any{"latitude": latitude, "longitude": longitude, "accuracy": 1})

	return p
}

// Offline cuts the browser off from the network.
func (p *Page) Offline() *Page {
	p.t.Helper()

	return p.network("go offline", true)
}

// Online connects the browser again.
func (p *Page) Online() *Page {
	p.t.Helper()

	return p.network("go online", false)
}

func (p *Page) network(what string, offline bool) *Page {
	p.t.Helper()
	p.cdp(what, "Network.enable", map[string]any{})
	p.cdp(what, "Network.emulateNetworkConditions", map[string]any{
		"offline": offline, "latency": 0, "downloadThroughput": -1, "uploadThroughput": -1,
	})

	return p
}

// SetCookie gives the browser a cookie for the application.
func (p *Page) SetCookie(name, value string) *Page {
	p.t.Helper()
	p.cdp("set the cookie "+quote(name), "Network.setCookie", map[string]any{"name": name, "value": value, "url": p.server.url})

	return p
}

// Cookie returns a cookie's value as the browser has it, or "" if there's no such cookie.
func (p *Page) Cookie(name string) string {
	p.t.Helper()

	value, _ := p.cookie(name)

	return value
}

func (p *Page) cookie(name string) (string, []string) {
	p.t.Helper()

	var cookies []struct{ Name, Value string }
	if err := p.tab.send("cookies", nil, &cookies); err != nil {
		p.fail("read the cookies", err.Error(), nil)
	}
	names := []string{}
	for _, cookie := range cookies {
		if cookie.Name == name {
			return cookie.Value, nil
		}
		names = append(names, cookie.Name)
	}
	slices.Sort(names)

	return "", names
}

// AssertHasCookie fails the test unless the browser has the cookie.
func (p *Page) AssertHasCookie(name string) *Page {
	p.t.Helper()

	if _, others := p.cookie(name); others != nil {
		p.fail("have the cookie "+quote(name), "there's no cookie "+quote(name), others)
	}

	return p
}

// AssertCookieMissing fails the test if the browser has the cookie.
func (p *Page) AssertCookieMissing(name string) *Page {
	p.t.Helper()

	if _, others := p.cookie(name); others == nil {
		p.fail("not have the cookie "+quote(name), "there's a cookie "+quote(name), nil)
	}

	return p
}

var modifiers = map[string]struct {
	bit, code int
	key       string
}{
	"alt": {1, 18, "Alt"}, "control": {2, 17, "Control"}, "meta": {4, 91, "Meta"}, "shift": {8, 16, "Shift"},
}

// HoldKey holds "shift", "control", "alt", or "meta" down until ReleaseKey, for the clicks in
// between, such as to choose several rows.
func (p *Page) HoldKey(key string) *Page {
	p.t.Helper()

	return p.modifier("hold "+quote(key), key, true)
}

// ReleaseKey lets go of a key that HoldKey is holding.
func (p *Page) ReleaseKey(key string) *Page {
	p.t.Helper()

	return p.modifier("release "+quote(key), key, false)
}

func (p *Page) modifier(what, name string, down bool) *Page {
	p.t.Helper()

	held, known := modifiers[name]
	if !known {
		p.fail(what, "there's no key to hold called "+quote(name), []string{"alt", "control", "meta", "shift"})
	}
	kind := "keyUp"
	p.emulated.modifiers &^= held.bit
	if down {
		kind = "rawKeyDown"
		p.emulated.modifiers |= held.bit
	}
	p.cdp(what, "Input.dispatchKeyEvent", map[string]any{
		"type": kind, "key": held.key, "code": held.key + "Left", "windowsVirtualKeyCode": held.code, "modifiers": p.emulated.modifiers,
	})

	return p
}

// WithinFrame runs steps inside an iframe, found by a CSS selector:
//
//	page.WithinFrame("#payment", func(frame *browser.Page) {
//		frame.Fill("Card number", "4242424242424242")
//	})
func (p *Page) WithinFrame(selector string, steps func(frame *Page)) *Page {
	p.t.Helper()

	what := "look within the frame " + quote(selector)
	var handle, id string
	json.Unmarshal(p.run(what, "frame", selector), &handle)
	if err := p.tab.send("contentFrame", p.inFrame(map[string]any{"selector": handle}), &id); err != nil || id == "" {
		p.fail(what, quote(selector)+" isn't a frame", nil)
	}

	frame := *p
	frame.frame, frame.scopes = id, nil
	steps(&frame)

	return p
}

// WithinPopup runs steps in a window or tab that the page opened itself, such as to sign in or
// pay, then closes it:
//
//	page.Press("Sign in with GitHub").WithinPopup(func(popup *browser.Page) {
//		popup.Press("Authorize")
//	})
func (p *Page) WithinPopup(steps func(popup *Page)) *Page {
	p.t.Helper()

	var id string
	if err := p.tab.send("popup", nil, &id); err != nil {
		p.fail("look within the popup", err.Error(), nil)
	}
	// It has its own page in the driver, reached over the same connection.
	tab := *p.tab
	tab.page = id
	popup := *p
	popup.tab, popup.frame, popup.scopes, popup.logs, popup.emulated = &tab, "", nil, &[]logEntry{}, &emulated{}

	steps(&popup)

	// The connection may have had trouble, which the page needs to know about too.
	p.tab.broken = tab.broken
	p.do("close the popup", "release", map[string]any{"page": id})

	return p
}

// inFrame points a command at the frame these steps are in, if they're in one.
func (p *Page) inFrame(payload map[string]any) map[string]any {
	if p.frame != "" {
		payload["frame"] = p.frame
	}

	return payload
}

func (p *Page) cdp(what, method string, params map[string]any) {
	p.t.Helper()
	p.do(what, "cdp", map[string]any{"method": method, "params": params})
}
