#!/usr/bin/env python3
"""Screenshots for verify-s10x evidence, taken with chrome-headless-shell. Run from the checkout root; SKILL.md says how."""
import base64, hashlib, html, io, json, mimetypes, os, re, subprocess, sys, tempfile, urllib.request, zipfile

TOOLS = os.path.abspath("cli/target/verify-tools")
CHROME = os.path.join(TOOLS, "chrome-headless-shell-linux64", "chrome-headless-shell")
# Name, URL and sha256 of each download; chrome-headless-shell is the Linux x64 build.
DOWNLOADS = [
    ("chrome.zip", "https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.91/linux64/chrome-headless-shell-linux64.zip", "95fd6e7f5c7244545102abd33ae7a01b58d84e19e646416a5a50f34d13c92a01"),
    ("xterm.js", "https://cdn.jsdelivr.net/npm/@xterm/xterm@5.5.0/lib/xterm.js", "1f991ac3b4b283ebf96e60ae23a00a52765dd3a2e46fa6fdda9f1aab032f7495"),
    ("xterm.css", "https://cdn.jsdelivr.net/npm/@xterm/xterm@5.5.0/css/xterm.css", "ba8e6985669488981ccf40c0cefe3aba80722cb6c92de7ad628b0bd717faf2b6"),
    ("github-markdown-light.css", "https://cdn.jsdelivr.net/npm/github-markdown-css@5.8.1/github-markdown-light.css", "a1a198514565120cb1660fcb4583e3eaa00d84294ef8cf989d6c6aa7ffc0e1c0"),
    ("mermaid.min.js", "https://cdn.jsdelivr.net/npm/mermaid@11.4.1/dist/mermaid.min.js", "a43bc1afd446f9c4cc66ac5dd45d02e8d65e26fc5344ec0ef787f88d6ddb6f9e"),
]
# The page writes the size of #t into its title once it has rendered; the first run reads it.
SIZE = "document.title = (() => { const r = document.getElementById('t').getBoundingClientRect(); return `size:${Math.ceil(r.width)}x${Math.ceil(r.height)}`; })();"


def install():
    os.makedirs(TOOLS, exist_ok=True)
    for name, url, sha256 in DOWNLOADS:
        data = urllib.request.urlopen(url).read()
        if hashlib.sha256(data).hexdigest() != sha256:
            sys.exit(f"sha256 of {url} does not match")
        if name != "chrome.zip":
            open(os.path.join(TOOLS, name), "wb").write(data)
            continue
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            for info in z.infolist():
                path = z.extract(info, TOOLS)
                if info.external_attr >> 16:
                    os.chmod(path, info.external_attr >> 16)


def tool(name):
    return "file://" + os.path.join(TOOLS, name)


def gh(*args, data=None):
    return subprocess.run(["gh", *args], input=data, capture_output=True, check=True).stdout


def markdown_page(src):
    repo = gh("repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner").decode().strip()
    body = json.dumps({"text": open(src, encoding="utf-8").read(), "mode": "gfm", "context": repo})
    rendered = gh("api", "markdown", "--input", "-", data=body.encode()).decode()

    # A private repo's images need a login the browser lacks, so read them with gh and inline them.
    def inline(m):
        url = html.unescape(m.group(1))
        ref, path = m.group(2), m.group(3)
        try:
            raw = gh("api", "-H", "Accept: application/vnd.github.raw", f"repos/{repo}/contents/{path}?ref={ref}")
        except subprocess.CalledProcessError:
            sys.exit(f"cannot read image {url}")
        mime = mimetypes.guess_type(path)[0] or "application/octet-stream"
        return f'src="data:{mime};base64,{base64.b64encode(raw).decode()}"'

    image = r'src="(https://github\.com/' + re.escape(repo) + r'/blob/([^/"]+)/([^"?]+)\?raw=true)"'
    rendered = re.sub(image, inline, rendered)
    # GitHub renders mermaid in the browser; do the same with the mermaid library.
    script = """
      mermaid.initialize({ startOnLoad: false });
      (async () => {
        for (const [i, s] of [...document.querySelectorAll('section[data-type="mermaid"]')].entries()) {
          const { svg } = await mermaid.render(`m${i}`, s.querySelector('pre').textContent);
          s.outerHTML = `<div>${svg}</div>`;
        }
        // The load event waits for the images; virtual time does not wait for img.decode().
        if (document.readyState !== 'complete') await new Promise((done) => addEventListener('load', done));
        %s
      })();
    """ % SIZE
    return f"""<!doctype html><meta charset="utf-8">
<link rel="stylesheet" href="{tool('github-markdown-light.css')}">
<script src="{tool('mermaid.min.js')}"></script>
<body style="margin:0"><article id="t" class="markdown-body" style="padding:24px">{rendered}</article>
<script>{script}</script></body>""", 1012


def terminal_page(src):
    text = open(src, encoding="utf-8", errors="replace", newline="").read()
    script = f"""
      const term = new Terminal({{ cols: 110, rows: 40, fontFamily: 'Noto Sans Mono CJK TC, monospace' }});
      term.open(document.getElementById('t'));
      term.write({json.dumps(text)}, () => {{ requestAnimationFrame(() => {{ {SIZE} }}); }});
    """
    return f"""<!doctype html><meta charset="utf-8">
<link rel="stylesheet" href="{tool('xterm.css')}">
<script src="{tool('xterm.js')}"></script>
<body style="margin:0;background:#000"><div id="t" style="display:inline-block;padding:8px"></div>
<script>{script}</script></body>""", 2000


def chrome(page, width, height, *args):
    cmd = [CHROME, "--no-sandbox", "--hide-scrollbars", "--virtual-time-budget=30000", f"--window-size={width},{height}", *args, page]
    return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout


def main():
    if sys.argv[1:] == ["install"]:
        return install()
    if len(sys.argv) != 4 or sys.argv[1] not in ("md", "tui"):
        sys.exit("usage: screenshot.py install | screenshot.py md|tui <file> <out.png>")
    mode, src, out = sys.argv[1:]
    page, width = markdown_page(src) if mode == "md" else terminal_page(src)
    with tempfile.TemporaryDirectory(dir=TOOLS) as tmp:
        path = os.path.join(tmp, "page.html")
        open(path, "w", encoding="utf-8").write(page)
        dom = chrome("file://" + path, width, 1000, "--dump-dom")
        found = re.search(r"<title>size:(\d+)x(\d+)</title>", dom)
        if not found:
            sys.exit("the page did not finish rendering")
        w, h = found.groups()
        if mode == "md":
            w = width
        chrome("file://" + path, w, h, f"--screenshot={os.path.abspath(out)}")


main()
