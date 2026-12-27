package browser

import (
	"encoding/base64"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// axe is the accessibility checker that Pest uses too (github.com/dequelabs/axe-core). Like the
// driver, it's downloaded the first time it's needed, and only if it's exactly this file.
const (
	axeVersion  = "4.14.1"
	axeChecksum = "29348999450cdf2849a8e70b7912fc2da85a849da39c0d0d5394f51d4a9ed95c"
)

// AssertNoAccessibilityIssues fails the test if the page has serious problems for people who use a
// screen reader or keyboard, such as a field with no label or text that's hard to read.
func (p *Page) AssertNoAccessibilityIssues() *Page {
	p.t.Helper()

	what := "pass the accessibility checks"
	script, err := axe()
	if err != nil {
		p.fail(what, err.Error(), nil)
	}
	p.do(what, "evaluate", p.inFrame(map[string]any{"expression": script + ";void 0"}))

	var issues []string
	expression := `axe.run(document).then((results) => results.violations
		.filter((violation) => ['critical', 'serious'].includes(violation.impact))
		.map((violation) => violation.help + ' (' + violation.nodes[0].target.join(' ') + ')'))`
	if err := p.tab.send("evaluate", p.inFrame(map[string]any{"expression": expression}), &issues); err != nil {
		p.fail(what, err.Error(), nil)
	}
	if len(issues) > 0 {
		p.fail(what, strings.Join(issues, "\n"), nil)
	}

	return p
}

func axe() (string, error) {
	path := filepath.Join(cacheDirectory(), "axe-"+axeVersion+".min.js")
	if _, err := os.Stat(path); err != nil {
		url := "https://cdn.jsdelivr.net/npm/axe-core@" + axeVersion + "/axe.min.js"
		if err := download(url, path, axeChecksum); err != nil {
			return "", fmt.Errorf("couldn't download the accessibility checker from %s: %w", url, err)
		}
	}
	script, err := os.ReadFile(path)

	return string(script), err
}

// Stops everything that moves, so the same page always gives the same picture.
const still = `document.head.insertAdjacentHTML('beforeend', '<style id="__still">*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }</style>')`

// AssertScreenshotMatches fails the test unless the page looks just like the picture at path. The
// first run saves that picture, so look at it and commit it. In CI, a missing picture fails.
//
//	page.AssertScreenshotMatches("testdata/screenshots/home.png")
func (p *Page) AssertScreenshotMatches(path string) *Page {
	p.t.Helper()

	what := "match the screenshot " + quote(path)
	expected, err := os.ReadFile(path)
	if err != nil && (!os.IsNotExist(err) || os.Getenv("CI") != "") {
		p.fail(what, "there's no picture to compare with. Run the test on your machine to save it, then commit it", nil)
	}
	p.Script(still)
	defer p.Script("document.getElementById('__still')?.remove()")

	if err != nil {
		return p.Screenshot(path)
	}

	actual := strings.TrimSuffix(screenshotPath(p.t.Name()), ".png") + "-actual.png"
	for deadline := time.Now().Add(p.tab.timeout); ; {
		p.Screenshot(actual)
		picture, err := os.ReadFile(actual)
		if err != nil {
			p.fail(what, err.Error(), nil)
		}
		var difference string
		json.Unmarshal(p.run(what, "compareImages", base64.StdEncoding.EncodeToString(expected), base64.StdEncoding.EncodeToString(picture)), &difference)
		if difference == "" {
			os.Remove(actual)

			return p
		}
		if time.Now().After(deadline) {
			p.fail(what, difference+"\n\nWhat it looks like now: "+actual, nil)
		}
	}
}
