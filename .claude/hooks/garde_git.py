"""PreToolUse hook on Bash: which Git and GitHub commands a session may run.

On Martin's computer, a session never stages, commits, pushes or moves the
work tree: Martin does (CLAUDE.md, "Git"). In a cloud session
(CLAUDE_CODE_REMOTE=true), nobody is there to run a commit script, so the
session stages, commits and pushes its own branch `claude/...`, and opens a
pull request that Martin squash-merges: `main` and every other branch stay
out of its reach, and it never merges. Commands that rewrite history or the
work tree (reset, rebase, merge, tag...) are refused everywhere.

The hook reads the command line the way a shell splits it into simple
commands, and fails closed: a line it cannot read and that names git is
refused, an option it does not know on a push or a branch change is
refused, and any crash of the hook exits with 2, the only code that makes
Claude Code block the call (the command in .claude/settings.json adds
`|| exit 2` for a missing interpreter). It guards against mistakes, not
against an adversary: the protection of `main` on GitHub is the last word.
"""

import json
import os
import posixpath
import re
import shlex
import subprocess
import sys

# Refused in every session, local or cloud.
ALWAYS_REFUSED = {
    "am",
    "cherry-pick",
    "clean",
    "filter-branch",
    "filter-repo",
    "http-push",
    "merge",
    "mv",
    "rebase",
    "replace",
    "reset",
    "restore",
    "revert",
    "rm",
    "send-pack",
    "stash",
    "subtree",
    "symbolic-ref",
    "tag",
    "update-ref",
    "worktree",
}
# Refused on Martin's computer; allowed in the cloud on a `claude/` branch.
LOCAL_ONLY_REFUSED = {"add", "checkout", "commit", "push", "switch"}

BRANCH_PREFIX = "claude/"
# Global options of git that take the next word as their value.
GLOBAL_WITH_VALUE = {"-C", "-c", "--git-dir", "--work-tree", "--namespace", "--exec-path", "--config-env"}
# Configuration that would turn a harmless command into a push or a commit.
CONFIG_REFUSED = ("alias.", "remote.", "push.", "branch.", "url.", "core.hookspath", "include")
# Words that run the command after them, and their options that take a value.
WRAPPERS = {
    "chronic": set(),
    "command": set(),
    "env": {"-u", "--unset", "-C", "--chdir", "-S", "--split-string"},
    "exec": {"-a"},
    "flock": {"-w", "--timeout", "-E", "--conflict-exit-code"},
    "ionice": {"-c", "-n", "-p", "-P", "-u"},
    "nice": {"-n", "--adjustment"},
    "nohup": set(),
    "stdbuf": {"-i", "-o", "-e"},
    "sudo": {"-u", "-g", "-C", "-D", "-h", "-p", "-r", "-t", "-U"},
    "time": {"-f", "--format", "-o", "--output"},
    "timeout": {"-s", "--signal", "-k", "--kill-after"},
    "xargs": {"-a", "-d", "-E", "-I", "-L", "-n", "-P", "-s", "--delimiter", "--max-args", "--max-procs"},
}
# Wrappers whose first plain word is a value (timeout DURATION, flock FILE).
WRAPPER_FIRST_VALUE = {"timeout", "flock"}
KEYWORDS = {"if", "then", "else", "elif", "fi", "do", "done", "while", "until", "for", "in", "case", "esac", "{", "}", "!", "[[", "]]"}
SHELLS = {"bash", "sh", "zsh", "dash", "ksh", "pwsh", "powershell", "cmd"}
OPERATORS = {";", ";;", "&", "&&", "|", "||", "|&", "(", ")", "\n", "\x01"}


class Refused(Exception):
    pass


def is_remote() -> bool:
    return os.environ.get("CLAUDE_CODE_REMOTE", "").lower() == "true"


# Stands for a backquote outside single quotes: the command between two of
# them is a command of its own, even inside double quotes.
BACKQUOTE = "\x01"


def prepared(text: str) -> str:
    """Read the line the way the shell does, in one pass that knows quotes:
    drop unquoted `#` comments and the bodies of here-documents (data, not
    commands), and mark backquotes. Raises ValueError when a here-document
    is never closed, so that the line is refused rather than half read."""
    out = []
    quote = None
    pending = []  # delimiters of here-documents opened on this line
    i = 0
    n = len(text)
    while i < n:
        char = text[i]
        if char == "\\" and quote != "'" and i + 1 < n:
            out.append(text[i : i + 2])
            i += 2
            continue
        if quote is None and text.startswith("$((", i):
            close = text.find("))", i)
            if close < 0 or re.search(r"\$\(|`", text[i + 3 : close]):
                raise ValueError("arithmetic expansion not read")
            out.append(" 0")
            i = close + 2
            continue
        if quote is None and char == "#" and (not out or (len(out[-1]) == 1 and out[-1] in " \t\n;&|()")):
            while i < n and text[i] != "\n":
                i += 1
            continue
        if quote is None and text.startswith("<<<", i):
            out.append("<<<")  # a here-string: one word, read as data
            i += 3
            continue
        if quote is None and text.startswith("<<", i):
            match = re.match(r"<<-?[ \t]*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\1(?=[\s;&|()<>]|$)", text[i:])
            if match is None and re.match(r"<<-?[ \t]*[^\s;&|()<>]", text[i:]):
                raise ValueError("here-document delimiter not read")
            if match:
                pending.append(match.group(2))
                out.append(" < ")
                i += match.end()
                continue
        if char == "\n" and quote is None and pending:
            out.append("\n")
            i += 1
            for delimiter in pending:
                while True:
                    end = text.find("\n", i)
                    line = text[i:] if end < 0 else text[i:end]
                    if end < 0 and line.strip() != delimiter:
                        raise ValueError("unclosed here-document")
                    i = n if end < 0 else end + 1
                    if line.strip() == delimiter:
                        break
                    if line.strip().startswith(delimiter):
                        raise ValueError("here-document end not read")
            pending = []
            continue
        if char == "`" and quote != "'":
            out.append(f" {BACKQUOTE}")
            i += 1
            continue
        if char in "'\"":
            if quote is None:
                quote = char
            elif quote == char:
                quote = None
        out.append(char)
        i += 1
    if pending:
        raise ValueError("here-document without body")
    return "".join(out)


def words_of(text: str):
    lexer = shlex.shlex(text, posix=True, punctuation_chars=";&|()<>\n" + BACKQUOTE)
    lexer.whitespace = " \t\r"
    lexer.whitespace_split = True
    lexer.commenters = ""
    return list(lexer)


def simple_commands(text: str):
    """Split a shell line into lists of words, one per simple command.

    Comments, redirections and their targets are dropped. Raises
    ValueError on an unclosed quote.
    """
    tokens = words_of(prepared(text))
    current = []
    i = 0
    while i < len(tokens):
        token = tokens[i]
        if token in OPERATORS or (set(token) <= set(";&|()\n" + BACKQUOTE) and token):
            if current:
                yield current
            current = []
        elif set(token) <= set("<>&") and ("<" in token or ">" in token):
            # `2>&1`, `> file`, `<<EOF`: the descriptor before and the
            # target after are not arguments.
            if current and current[-1].isdigit():
                current.pop()
            i += 1
        else:
            current.append(token)
        i += 1
    if current:
        yield current


def program(word: str) -> str:
    name = posixpath.basename(word.replace("\\", "/")).lower()
    return name[:-4] if name.endswith(".exe") else name


def command_position(words):
    """Index of the program a simple command runs, past assignments,
    shell keywords and wrappers such as `timeout 60` or `env -u X`."""
    i = 0
    while i < len(words):
        word = words[i]
        name = program(word)
        if word in KEYWORDS:
            i += 1
        elif re.match(r"^[A-Za-z_][A-Za-z0-9_]*=", word):
            i += 1
        elif name in WRAPPERS:
            with_value = WRAPPERS[name]
            i += 1
            while i < len(words) and words[i].startswith("-"):
                i += 2 if words[i] in with_value else 1
            if name in WRAPPER_FIRST_VALUE and i < len(words):
                i += 1
        else:
            return i
    return i


def inner_scripts(words, position):
    """Scripts that a command runs inside its words: `bash -c '...'`,
    `eval ...`, `"$(...)"`, `submodule foreach '...'`."""
    scripts = []
    if position < len(words):
        name = program(words[position])
        if name in SHELLS or name == "eval" or "foreach" in words:
            scripts.extend(words[position + 1 :])
    for word in words:
        for match in re.finditer(r"\$\((.*)", word, flags=re.S):
            scripts.append(match.group(1))
        # "`...`" inside double quotes: the parts between the marks.
        scripts.extend(word.split(BACKQUOTE)[1::2])
    return scripts


def invocations(text, depth=0):
    """Yield (program, at_command_position, args) for each run of git or gh,
    in the line and in the scripts its commands run."""
    for words in simple_commands(text):
        position = command_position(words)
        for i, word in enumerate(words):
            name = program(word)
            if name in ("git", "gh"):
                yield name, i == position, words[i + 1 :]
        if depth < 4:
            for script in inner_scripts(words, position):
                if re.search(r"\b(git|gh)\b", script):
                    yield from invocations(script, depth + 1)


def split_global(args):
    """Separate git's global options from its subcommand and arguments."""
    directory = None
    configs = []
    other_repository = False
    i = 0
    while i < len(args):
        arg = args[i]
        name, _, value = arg.partition("=")
        if arg in GLOBAL_WITH_VALUE:
            value = args[i + 1] if i + 1 < len(args) else ""
            if arg == "-C":
                directory = os.path.join(directory or "", value)
            elif arg == "-c":
                configs.append(value)
            elif arg == "--config-env":
                configs.append(value)
            else:
                other_repository = other_repository or arg in ("--git-dir", "--work-tree")
            i += 2
        elif arg.startswith("-"):
            if name in ("--git-dir", "--work-tree"):
                other_repository = True
            if name == "--config-env":
                configs.append(value)
            i += 1
        else:
            return directory, configs, other_repository, arg, args[i + 1 :]
    return directory, configs, other_repository, None, []


def run_git(args, directory, cwd):
    where = os.path.join(cwd, directory) if directory else cwd
    try:
        out = subprocess.run(["git", *args], cwd=where, capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None
    return out.stdout.strip() if out.returncode == 0 else None


def own_branch(name) -> bool:
    if not name:
        return False
    if name.startswith("refs/heads/"):
        name = name[len("refs/heads/") :]
    return (
        name.startswith(BRANCH_PREFIX)
        and len(name) > len(BRANCH_PREFIX)
        and ".." not in name
        and not name.endswith("/")
        and "@{" not in name
    )


PUSH_FLAGS = {"-u", "--set-upstream", "-q", "--quiet", "-v", "--verbose", "-n", "--dry-run", "--no-verify", "--porcelain", "--progress"}
PUSH_WITH_VALUE = {"-o", "--push-option"}


def check_push(args):
    """In the cloud, a push names its remote and only `claude/` branches."""
    positional = []
    i = 0
    while i < len(args):
        arg = args[i]
        if arg in PUSH_WITH_VALUE:
            i += 2
            continue
        if arg.startswith("--push-option="):
            i += 1
            continue
        if arg.startswith("-"):
            if arg in PUSH_FLAGS or (
                re.fullmatch(r"-[uqvn]+", arg) is not None
            ):
                i += 1
                continue
            raise Refused(
                f"`git push {arg}` : seules {', '.join(sorted(PUSH_FLAGS))} et -o sont permises "
                "(ni force, ni suppression, ni envoi en masse)"
            )
        positional.append(arg)
        i += 1
    refspecs = positional[1:]
    if not refspecs:
        raise Refused(f"`git push` nomme sa branche : git push -u origin {BRANCH_PREFIX}<nom>")
    for spec in refspecs:
        if spec.startswith("+"):
            raise Refused(f"`{spec}` force l'envoi")
        src, sep, dst = spec.partition(":")
        if sep and not src:
            raise Refused(f"`{spec}` supprime une branche distante")
        target = dst if sep else src
        if not own_branch(target):
            raise Refused(f"`{spec}` vise une autre branche que {BRANCH_PREFIX}… (nomme-la, HEAD ne suffit pas)")


def check_checkout(sub, args):
    """In the cloud, create a `claude/` branch or go to one, nothing else."""
    creates = {"-b", "-B"} if sub == "checkout" else {"-c", "-C", "--create", "--force-create"}
    harmless = {"-q", "--quiet", "-t", "--track", "--no-track"}
    created = None
    positional = []
    i = 0
    while i < len(args):
        arg = args[i]
        if arg in creates:
            created = args[i + 1] if i + 1 < len(args) else ""
            i += 2
            continue
        if arg.startswith("-") and arg not in harmless:
            raise Refused(f"`git {sub} {arg}` : seule la création ou le passage sur une branche {BRANCH_PREFIX}… est permis")
        if not arg.startswith("-"):
            positional.append(arg)
        i += 1
    if created is not None:
        if not own_branch(created):
            raise Refused(f"`git {sub}` ne crée qu'une branche {BRANCH_PREFIX}…")
        if len(positional) > 1:
            raise Refused(f"`git {sub}` : un seul point de départ")
        return
    if len(positional) != 1 or not own_branch(positional[0]):
        raise Refused(f"`git {sub}` ne va que sur une branche {BRANCH_PREFIX}…, sans restaurer de fichier")


def check_config(args):
    reads = {"--get", "--get-all", "--get-regexp", "-l", "--list", "--show-origin", "--show-scope", "--name-only", "get", "list"}
    if any(a in reads for a in args):
        return
    if len(args) == 1 and not args[0].startswith("-"):
        return  # `git config user.email` reads one key
    raise Refused("`git config` en écriture est réservé à Martin")


def check_gh(args, remote):
    """GitHub: read anything; in the cloud, open and annotate a pull request
    through `gh api`; never merge, release, or touch a branch or a ref."""
    # Global options before the subcommand (`gh -R o/r pr merge`).
    while args and args[0].startswith("-"):
        args = args[2:] if args[0] in ("-R", "--repo") else args[1:]
    if not args:
        return
    if args[0] in ("alias", "extension", "extensions", "ext"):
        raise Refused(f"`gh {args[0]}` : refusé")
    if args[0] in ("pr", "release", "repo", "workflow", "run", "secret", "variable", "ruleset", "label"):
        if args[0] == "pr" and len(args) > 1 and args[1] in ("view", "list", "diff", "checks", "status"):
            return
        if args[0] in ("release", "repo", "run", "workflow") and len(args) > 1 and args[1] in ("view", "list"):
            return
        raise Refused(
            f"`gh {' '.join(args[:2])}` : lis par `gh api`, et dans le cloud ouvre la pull request "
            "par `gh api -X POST repos/<o>/<r>/pulls` ; le reste est à Martin"
        )
    if args[0] != "api":
        return
    method = None
    endpoint = None
    i = 1
    writes = False
    while i < len(args):
        arg = args[i]
        if arg in ("-X", "--method"):
            method = (args[i + 1] if i + 1 < len(args) else "").upper()
            i += 2
            continue
        if arg.startswith("--method="):
            method = arg.split("=", 1)[1].upper()
        elif arg.startswith("-X"):
            method = arg[2:].upper()
        elif re.match(r"-[a-zA-Z]{2}", arg) and re.search(r"[XfFp]", arg.split("=", 1)[0]):
            # Combined short options (`-iXPUT`, `-ifbase=main`, `-p x`):
            # not read, so refused when they may write.
            raise Refused(f"`gh api {arg}` : écris chaque option à part")
        elif arg in ("-p", "--preview") or arg.startswith("--preview="):
            raise Refused(f"`gh api {arg}` : écris chaque option à part")
        elif arg in ("-f", "-F", "--field", "--raw-field", "--input"):
            writes = True
            i += 2
            continue
        elif arg in ("-H", "--header", "-q", "--jq", "-t", "--template", "--hostname", "--cache"):
            i += 2  # an option whose value is not the endpoint
            continue
        elif arg.startswith(("--field=", "--raw-field=", "--input=")) or (
            arg[:2] in ("-f", "-F") and len(arg) > 2
        ):
            writes = True
        elif not arg.startswith("-") and endpoint is None:
            endpoint = arg
        i += 1
    if method is None:
        # gh api sends a POST when it is given fields and no method.
        method = "POST" if writes else "GET"
    if method == "GET":
        return
    allowed = re.compile(
        r"/?repos/[^/]+/[^/]+/(pulls|pulls/\d+|pulls/\d+/(requested_reviewers|comments|reviews)"
        r"|issues/\d+/(assignees|comments|labels))"
    )
    if not remote:
        raise Refused("`gh api` en écriture : en local, c'est Martin qui publie")
    if endpoint is None or allowed.fullmatch(endpoint.split("?")[0]) is None:
        raise Refused(f"`gh api -X {method} {endpoint}` : seule l'ouverture et l'annotation d'une pull request sont permises")


def check(command: str, remote: bool, cwd: str):
    try:
        found = list(invocations(command))
    except ValueError:
        if re.search(r"\b(git|gh)\b", command):
            raise Refused("ligne de commande illisible qui nomme git ou gh, refusée par prudence")
        return
    for name, at_command, args in found:
        if name == "gh":
            check_gh(args, remote)
            continue
        directory, configs, other_repository, sub, rest = split_global(args)
        if sub is None:
            continue
        for config in configs:
            if config.lower().startswith(CONFIG_REFUSED):
                raise Refused(f"`git -c {config}` change ce que fait git : refusé")
        if at_command and sub.startswith("$"):
            raise Refused(f"`git {sub}` : sous-commande inconnue avant exécution, refusée")
        if sub in ALWAYS_REFUSED:
            raise Refused(f"`git {sub}` est réservé à Martin (CLAUDE.md, « Git »)")
        if sub == "config":
            check_config(rest)
            continue
        if sub == "submodule" and "foreach" in rest:
            raise Refused("`git submodule foreach` : refusé")
        if at_command and sub not in LOCAL_ONLY_REFUSED and run_git(["config", "--get", f"alias.{sub}"], directory, cwd):
            raise Refused(f"`git {sub}` est un alias : écris la commande qu'il remplace")
        if sub not in LOCAL_ONLY_REFUSED:
            continue
        if not remote:
            raise Refused(
                f"`git {sub}` : en local, Martin committe, pousse et change de branche "
                "lui-même (CLAUDE.md, « Git ») ; écris le script de commits"
            )
        if sub in ("checkout", "switch"):
            check_checkout(sub, rest)
        elif sub == "push":
            check_push(rest)
        else:
            if other_repository:
                raise Refused(f"`git {sub}` sur un autre dépôt (--git-dir, --work-tree) : refusé")
            branch = run_git(["symbolic-ref", "--quiet", "--short", "HEAD"], directory, cwd)
            if not own_branch(branch):
                raise Refused(
                    f"`git {sub}` hors d'une branche {BRANCH_PREFIX}… (branche courante : "
                    f"{branch or 'HEAD détaché'})"
                )


def main() -> int:
    try:
        # The bytes, decoded as UTF-8 whatever the console code page.
        data = json.loads(sys.stdin.buffer.read().decode("utf-8"))
        command = data["tool_input"]["command"]
        if not isinstance(command, str):
            raise TypeError("command")
        cwd = data.get("cwd") or os.getcwd()
        if not isinstance(cwd, str):
            raise TypeError("cwd")
        if re.search(r"\b(GIT_DIR|GIT_WORK_TREE)=", command) and re.search(r"\b(add|commit)\b", command) and is_remote():
            raise Refused("GIT_DIR ou GIT_WORK_TREE avec add ou commit : refusé")
        check(command, is_remote(), cwd)
    except Refused as refusal:
        print(f"garde Git : {refusal}", file=sys.stderr)
        return 2
    except Exception as error:  # noqa: BLE001 - a crash must block, never let the command through
        print(f"garde Git : erreur du garde ({type(error).__name__}: {error}), commande refusée", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
