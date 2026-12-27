package browser_test

import (
	"testing"

	browser "github.com/jackbayliss/laravel-browser/go"
)

func TestSettingUpTheBrowser(t *testing.T) {
	t.Parallel()

	browser.Open(t, newClient(t)).
		Locale("da-DK").
		Timezone("Asia/Tokyo").
		On(browser.IPhone15).
		Geolocation(55.5, 12.5).
		Visit("/pages/settings").
		AssertSeeIn("#locale", "da-DK da-DK").
		AssertSeeIn("#timezone", "Asia/Tokyo").
		AssertSeeIn("#size", "393 touch true").
		Press("Where am I?").AssertSeeIn("#place", "55.5, 12.5").
		Offline().AssertSeeIn("#network", "offline").
		Online().AssertSeeIn("#network", "online").
		Visit("/headers").
		AssertSeeIn("#agent", "iPhone").
		AssertSeeIn("#language", "da-DK")
}

func TestCookiesAndHeldKeys(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/settings").
		SetCookie("flavour", "oatmeal").
		AssertHasCookie("flavour").
		AssertCookieMissing("theme").
		Press("Remember").AssertSee("saved").
		AssertHasCookie("theme").
		HoldKey("shift").Press("Choose").AssertSeeIn("#said", "shift click").
		ReleaseKey("shift").Press("Choose").AssertScript("document.querySelector('#said').textContent", "click")

	if got := page.Cookie("flavour"); got != "oatmeal" {
		t.Errorf("Cookie = %q", got)
	}
}

func TestStepsInsideAFrame(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/settings").
		WithinFrame("#inner", func(frame *browser.Page) {
			frame.Fill("Card number", "4242").Press("Pay").AssertSee("paid 4242").AssertPathIs("/pages/frame")
		}).
		AssertDontSee("paid 4242")
}

func TestStepsInAPopup(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/settings").
		Press("Pay in a window").
		WithinPopup(func(popup *browser.Page) {
			popup.Fill("Card number", "4242").Press("Pay").AssertSee("paid 4242").AssertPathIs("/pages/frame")
		}).
		AssertPathIs("/pages/settings").
		Press("Choose").AssertSee("click")
}
