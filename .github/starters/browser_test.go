package tests

import (
	"testing"

	browser "github.com/jackbayliss/laravel-browser/go"
)

func TestTheWelcomePageRendersInABrowser(t *testing.T) {
	browser.Visit(t, New(t), "/").
		AssertTitle("Laravel").
		AssertSee("Let's get started").
		AssertNoJavaScriptErrors()
}
