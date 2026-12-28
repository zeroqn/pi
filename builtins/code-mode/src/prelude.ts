/**
 * The Python prelude's base half — the names code mode owns (the contract in ticket 05 of
 * the rlm-extension map, and tickets 03/05 of the code-mode map).
 *
 * A pure string builder. The helpers resolve relative paths against ROOT, and every host
 * function it wraps is injected per feed, so the names it mentions are only resolved when
 * a cell actually calls one.
 *
 * The other half — `_Rlm`, `agent_message`, `find_models`, `skills`/`skill` — is rlm's
 * contribution, appended by the contribution ledger at kernel start (ticket 03, C4/C5).
 * The split is a concatenation, not a rewrite: the names a cell sees are the same.
 */
/**
 * The Python prelude fed to a fresh kernel — the contract in ticket 05.
 *
 * A pure string builder. The helpers resolve relative paths against ROOT, and every
 * host function it wraps is injected per feed, so the names it mentions are only
 * resolved when a cell actually calls one.
 */

export function prelude(root: string, scratch: string): string {
	return `import os, json

ROOT = ${JSON.stringify(root)}
SCRATCH = ${JSON.stringify(scratch)}

def _abs(p):
    p = str(p)
    return p if p.startswith("/") else ROOT + "/" + p

def read_text(path):
    with open(_abs(path)) as f:
        return f.read()

def write_text(path, text):
    with open(_abs(path), "w") as f:
        f.write(text)
    return len(text)

def exists(path):
    try:
        os.stat(_abs(path))
        return True
    except Exception:
        return False

def edit_text(path, old, new, count=1):
    text = read_text(path)
    if old not in text:
        raise ValueError("oldText not found in " + _abs(path))
    write_text(path, text.replace(old, new, count))
    return "ok"

def walk(root="."):
    stack = [_abs(root)]
    out = []
    while stack:
        d = stack.pop()
        for name in os.listdir(d):
            p = d + "/" + name
            try:
                os.listdir(p)
                out.append(p + "/")
                stack.append(p)
            except Exception:
                out.append(p)
    return sorted(out)

def read_json(path):
    return json.loads(read_text(path))

def write_json(path, value, indent=2):
    write_text(path, json.dumps(value, indent=indent))
    return "ok"

def mkdirp(path):
    try:
        os.makedirs(_abs(path))
    except Exception:
        pass
    return _abs(path)

class BgHandle:
    def __init__(self, handle_id):
        self.id = handle_id

    def poll(self):
        return bg_poll(self.id)

    def output(self, tail_bytes=None):
        return bg_read(self.id)

    def kill(self):
        return bg_kill(self.id)

    def extend(self, seconds):
        return bg_extend(self.id, seconds)

async def bash(command, timeout=None, background=False):
    result = await bash_host(command, timeout, background)
    if isinstance(result, dict) and result.get("id"):
        if result.get("promoted"):
            print("Foreground command continues as " + result["id"] + ". " + result["stall"])
        return BgHandle(result["id"])
    return result

`;
}
