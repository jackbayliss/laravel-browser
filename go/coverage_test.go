package browser_test

import (
	"path/filepath"
	"strings"
	"testing"

	browser "github.com/jackbayliss/laravel-browser/go"
)

func TestAccessibilityAndScreenshots(t *testing.T) {
	t.Parallel()
	picture := filepath.Join(t.TempDir(), "screenshots", "home.png")
	page := browser.Visit(t, newClient(t), "/pages/accessible")

	page.Screenshot(picture).AssertNoAccessibilityIssues().AssertScreenshotMatches(picture)
}

func TestMoreWaysToUseAPage(t *testing.T) {
	t.Parallel()

	browser.Visit(t, newClient(t), "/pages/coverage").
		DoubleClick("Twice").AssertSeeIn("#said", "twice").
		RightClick("Options").AssertSeeIn("#said", "context").
		Drag("#card", "#done").AssertSeeIn("#said", "dropped").
		DragBy("#handle", 30, 10).AssertSeeIn("#said", "moved 30 10").
		Clear("Name").AssertValue("Name", "").
		ScrollTo("Far away").AssertScript("window.scrollY > 0", true).
		AssertDontSee("Hidden until hovered").
		Hover("Menu").AssertSee("Hidden until hovered")
}

func TestMoreAssertions(t *testing.T) {
	t.Parallel()

	page := browser.Visit(t, newClient(t), "/pages/coverage?sort=name#top").
		AssertDontSeeIn("h1, #said", "nothing like this").
		AssertSeeAnythingIn(".docs").
		AssertSeeNothingIn("#empty").
		AssertSeeLink("Docs").
		AssertDontSeeLink("Pricing").
		AssertPathIsNot("/").
		AssertPathBeginsWith("/pages").
		AssertPathEndsWith("coverage").
		AssertPathContains("es/cov").
		AssertURLIs("/pages/coverage?sort=name#top").
		AssertFragmentIs("top").
		AssertFragmentIsNot("bottom").
		AssertFragmentBeginsWith("to").
		AssertTitleContains("Coverage").
		AssertQueryStringPresent("sort").
		AssertQueryStringHas("sort", "name").
		AssertQueryStringMissing("page").
		AssertAttribute(".docs", "href", "/pages/second").
		AssertAttributeContains(".docs", "rel", "help").
		AssertAttributeDoesntContain(".docs", "rel", "nofollow").
		AssertAttributeMissing(".docs", "target").
		AssertAriaAttribute(".docs", "label", "Read the docs").
		AssertDataAttribute(".docs", "kind", "guide").
		AssertPresent("#hidden").
		AssertNotPresent("#nowhere").
		AssertNotFocused("Name").
		Click("Name").AssertFocused("Name").
		AssertSelected("Colour", "Green").
		AssertNotSelected("Colour", "r").
		AssertValueIsNot("Name", "Abigail").
		Press("Rename soon").AssertValueIsNot("Name", "Taylor").
		AssertScript("(document.querySelector('#name').value = 'Taylor')", "Taylor").
		AssertIndeterminate("Some of them").
		AssertSourceHas(`data-kind="guide"`).
		AssertSourceMissing("data-nothing").
		AssertScript("document.title", "Coverage page").
		AssertNoBrokenImages().
		AssertNoSmoke().
		Press("Warn soon").AssertDialogOpened("Later").AcceptDialog()

	if got := page.Value("Name"); got != "Taylor" {
		t.Errorf("Value = %q", got)
	}
	if got := page.Attribute(".docs", "data-kind"); got != "guide" {
		t.Errorf("Attribute = %q", got)
	}
	if got := page.Title(); got != "Coverage page" {
		t.Errorf("Title = %q", got)
	}
	if got := page.Content(); !strings.Contains(got, "Far away") {
		t.Errorf("Content = %q", got)
	}
}
