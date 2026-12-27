package browser

import (
	"encoding/json"
	"fmt"
)

// DoubleClick clicks something twice, named by its text.
func (p *Page) DoubleClick(name string) *Page {
	p.t.Helper()
	p.act("double click "+quote(name), "click", "click", map[string]any{"clickCount": 2}, name)

	return p
}

// RightClick opens the context menu of something, named by its text.
func (p *Page) RightClick(name string) *Page {
	p.t.Helper()
	p.act("right click "+quote(name), "click", "click", map[string]any{"button": "right"}, name)

	return p
}

// Hover puts the mouse over something, named by its text, as for a menu that opens on hover.
func (p *Page) Hover(name string) *Page {
	p.t.Helper()

	what := "hover over " + quote(name)
	var point struct{ X, Y float64 }
	if err := p.tab.send("point", p.inFrame(map[string]any{"selector": p.element(what, name)}), &point); err != nil {
		p.fail(what, err.Error(), nil)
	}
	p.do(what, "cdp", map[string]any{"method": "Input.dispatchMouseEvent", "params": map[string]any{
		"type": "mouseMoved", "x": point.X, "y": point.Y,
	}})

	return p
}

// Drag drags one thing onto another, each named by its text or a CSS selector.
func (p *Page) Drag(from, to string) *Page {
	p.t.Helper()

	what := fmt.Sprintf("drag %q to %q", from, to)
	source := p.element(what, from)
	p.do(what, "drag", p.inFrame(map[string]any{"selector": source, "target": p.element(what, to)}))

	return p
}

// DragBy drags something a number of CSS pixels to the right and down. Negative numbers go left
// and up.
func (p *Page) DragBy(name string, x, y int) *Page {
	p.t.Helper()

	what := "drag " + quote(name)
	p.do(what, "drag", p.inFrame(map[string]any{"selector": p.element(what, name), "offset": []int{x, y}}))

	return p
}

// Clear empties a field, named by its label.
func (p *Page) Clear(field string) *Page {
	p.t.Helper()

	return p.Fill(field, "")
}

// ScrollTo scrolls until something, named by its text, is in the middle of the page.
func (p *Page) ScrollTo(name string) *Page {
	p.t.Helper()
	p.run("scroll to "+quote(name), "scrollTo", name)

	return p
}

// element waits until something can be clicked, and returns the driver's handle for it.
func (p *Page) element(what, name string) string {
	p.t.Helper()

	var handle string
	json.Unmarshal(p.run(what, "click", name), &handle)

	return handle
}
