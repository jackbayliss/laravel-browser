package browser

import (
	"bufio"
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"time"
)

// driverVersion is the browser-driver release this package talks to, and checksums are the
// SHA-256 of its binaries, so a download that isn't exactly that release never runs.
const driverVersion = "0.3.1"

var checksums = map[string]string{
	"driverd-darwin-arm64":    "95d144c19d6667a9a72835c5099ee14f3f64843d89bc5e76ba216470747c5a5d",
	"driverd-darwin-x64":      "26cbe2bb857e2ca4a55ae3a1b243013df09189ff89519081797fd7a9a4a48ecd",
	"driverd-linux-arm64":     "c0dd28bc830a759572a01f7a456c55561e7c8223ba1be59132950f437a5a5914",
	"driverd-linux-x64":       "011eb1871524c5e10f33694dc878dd406c941ce3f90cf99f337efea27e491c74",
	"driverd-windows-x64.exe": "a691237df9d4c12406855349d37811da1f1c496d5f22b7ed3b6b947a3825e34d",
}

// startDriver starts the one driver, and its one Chrome, that every test in this process shares.
// It's never stopped: the driver exits when its stdin closes, which happens however the process
// ends, so it can't be left running.
var startDriver = sync.OnceValues(func() (string, error) {
	binary, err := driverBinary()
	if err != nil {
		return "", err
	}

	var args []string
	if headed() {
		args = append(args, "--headed")
	}
	for flag, name := range map[string]string{
		"--chrome":          "BROWSER_DRIVER_CHROME",
		"--window":          "BROWSER_DRIVER_WINDOW",
		"--pool":            "BROWSER_DRIVER_POOL",
		"--animation-speed": "BROWSER_DRIVER_ANIMATION_SPEED",
	} {
		if value := os.Getenv(name); value != "" {
			args = append(args, flag, value)
		}
	}
	for _, argument := range strings.Fields(os.Getenv("BROWSER_DRIVER_CHROME_ARGS")) {
		args = append(args, "--chrome-arg", argument)
	}

	command := exec.Command(binary, args...)
	stdin, err := command.StdinPipe()
	if err != nil {
		return "", err
	}
	stdout, err := command.StdoutPipe()
	if err != nil {
		return "", err
	}
	var said bytes.Buffer
	command.Stderr = &said
	if err := command.Start(); err != nil {
		return "", fmt.Errorf("the browser driver didn't start: %w", err)
	}

	line, _ := bufio.NewReader(stdout).ReadString('\n')
	listening, ok := strings.CutPrefix(strings.TrimSpace(line), "listening ")
	if !ok {
		stdin.Close()
		command.Wait()

		return "", fmt.Errorf("the browser didn't start: %s", strings.TrimPrefix(strings.TrimSpace(said.String()), "Error: "))
	}

	address, version, _ := strings.Cut(listening, " ")
	if version != "driverd/"+driverVersion {
		stdin.Close()

		return "", fmt.Errorf("BROWSER_DRIVER_BINARY is %s, but this package needs driverd/%s", version, driverVersion)
	}

	// Waiting holds on to the driver's stdin, which the garbage collector would close otherwise.
	go command.Wait()

	return address, nil
})

// headed reports whether to show the browser's window, as HEADED=1 asks.
func headed() bool {
	for _, name := range []string{"HEADED", "BROWSER_DRIVER_HEADED"} {
		switch strings.ToLower(os.Getenv(name)) {
		case "", "0", "false", "off", "no":
		default:
			return true
		}
	}

	return false
}

// driverBinary returns the driver to run, downloading it the first time. The cache is the one the
// PHP package uses, so a machine fetches each version once.
func driverBinary() (string, error) {
	if binary := os.Getenv("BROWSER_DRIVER_BINARY"); binary != "" {
		return binary, nil
	}

	arch := map[string]string{"amd64": "x64", "arm64": "arm64"}[runtime.GOARCH]
	file := fmt.Sprintf("driverd-%s-%s", runtime.GOOS, arch)
	if runtime.GOOS == "windows" {
		file += ".exe"
	}
	checksum, ok := checksums[file]
	if !ok {
		return "", fmt.Errorf("there's no browser driver for %s/%s: build one from github.com/jackbayliss/browser-driver and set BROWSER_DRIVER_BINARY to it", runtime.GOOS, runtime.GOARCH)
	}

	path := filepath.Join(cacheDirectory(), "v"+driverVersion, file)
	if _, err := os.Stat(path); err == nil {
		return path, nil
	}

	from := os.Getenv("BROWSER_DRIVER_DOWNLOAD_URL")
	if from == "" {
		from = "https://github.com/jackbayliss/browser-driver/releases/download"
	}
	url := fmt.Sprintf("%s/v%s/%s", strings.TrimRight(from, "/"), driverVersion, file)
	if err := download(url, path, checksum); err != nil {
		return "", fmt.Errorf("couldn't download the browser driver from %s: %w. Download it yourself and set BROWSER_DRIVER_BINARY to its path", url, err)
	}

	return path, nil
}

// cacheDirectory is where downloads are kept.
func cacheDirectory() string {
	if directory := os.Getenv("BROWSER_DRIVER_CACHE"); directory != "" {
		return directory
	}
	cache, err := os.UserCacheDir()
	if err != nil {
		cache = os.TempDir()
	}

	return filepath.Join(cache, "browser-driver")
}

// download saves url to path once its checksum matches. It writes to a name of its own first, so
// test processes that all start at once never run each other's half-written file.
func download(url, path, checksum string) error {
	client := http.Client{Timeout: 2 * time.Minute}
	res, err := client.Get(url)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return errors.New(res.Status)
	}
	binary, err := io.ReadAll(res.Body)
	if err != nil {
		return err
	}
	if sum := sha256.Sum256(binary); hex.EncodeToString(sum[:]) != checksum {
		return errors.New("the file isn't the one that was released")
	}

	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	temporary := fmt.Sprintf("%s.%d.tmp", path, os.Getpid())
	if err := os.WriteFile(temporary, binary, 0o755); err != nil {
		return err
	}
	if err := os.Rename(temporary, path); err != nil {
		os.Remove(temporary)
		if _, exists := os.Stat(path); exists != nil {
			return err
		}
	}

	return nil
}

// A connection drives one page. Closing it hands the page back to the driver, which wipes it for
// the next test.
type connection struct {
	conn    net.Conn
	reader  *bufio.Reader
	page    string
	timeout time.Duration
	broken  error
}

// open connects to the driver and takes a page of its own, with no cookies or storage in it.
func open(timeout time.Duration) (*connection, error) {
	address, err := startDriver()
	if err != nil {
		return nil, err
	}
	conn, err := net.Dial("tcp", address)
	if err != nil {
		return nil, fmt.Errorf("the browser driver went away: %w", err)
	}

	c := &connection{conn: conn, reader: bufio.NewReader(conn), timeout: timeout}
	if err := c.send("newPage", nil, &c.page); err != nil {
		conn.Close()

		return nil, err
	}

	return c, nil
}

// send runs a command and decodes what it returns into value, unless value is nil.
func (c *connection) send(command string, payload map[string]any, value any) error {
	// Every wait has a limit of its own, so only a browser that hung takes this long.
	return c.sendWithin(c.timeout+time.Minute, command, payload, value)
}

func (c *connection) sendWithin(limit time.Duration, command string, payload map[string]any, value any) error {
	if c.broken != nil {
		return c.broken
	}
	request := map[string]any{"id": 1, "cmd": command, "timeout": c.timeout.Milliseconds()}
	if c.page != "" {
		request["page"] = c.page
	}
	for key, argument := range payload {
		request[key] = argument
	}
	line, err := json.Marshal(request)
	if err != nil {
		return err
	}

	c.conn.SetDeadline(time.Now().Add(limit))
	_, err = c.conn.Write(append(line, '\n'))
	var reply []byte
	if err == nil {
		reply, err = c.reader.ReadBytes('\n')
	}
	if err != nil {
		// The reply may still come, and mustn't be taken for the next command's.
		c.broken = fmt.Errorf("the browser went away: %w", err)

		return c.broken
	}

	var response struct {
		OK    bool            `json:"ok"`
		Value json.RawMessage `json:"value"`
		Error string          `json:"error"`
	}
	if err := json.Unmarshal(reply, &response); err != nil {
		return err
	}
	if !response.OK {
		return errors.New(response.Error)
	}
	if value == nil {
		return nil
	}

	return json.Unmarshal(response.Value, value)
}
