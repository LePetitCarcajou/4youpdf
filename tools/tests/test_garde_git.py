"""Tests of .claude/hooks/garde_git.py: python -m unittest discover -s tools/tests"""

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HOOK = ROOT / ".claude" / "hooks" / "garde_git.py"

spec = importlib.util.spec_from_file_location("garde_git", HOOK)
garde_git = importlib.util.module_from_spec(spec)
spec.loader.exec_module(garde_git)

GIT_ENV = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}


def git(cwd, *args):
    subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, env=GIT_ENV)


class Repo:
    """A throwaway repository whose HEAD is on the given branch."""

    def __init__(self, test, branch):
        tmp = tempfile.TemporaryDirectory()
        test.addCleanup(tmp.cleanup)
        self.path = tmp.name
        git(self.path, "init", "-q", "-b", branch)

    def allowed(self, command, remote=True):
        try:
            garde_git.check(command, remote, self.path)
        except garde_git.Refused:
            return False
        return True


class LocalSessionTest(unittest.TestCase):
    def setUp(self):
        self.repo = Repo(self, "claude/work")

    def test_a_local_session_neither_stages_nor_commits_nor_pushes(self):
        for command in (
            "git add -A",
            "git commit -s -m x",
            "git push -u origin claude/work",
            "git checkout -b claude/other",
            "git switch claude/work",
            "gh api -X POST repos/o/r/pulls -f title=x",
            "gh pr merge 1 --squash",
            "gh alias set m 'pr merge'",
        ):
            with self.subTest(command=command):
                self.assertFalse(self.repo.allowed(command, remote=False))

    def test_a_local_session_reads_the_history(self):
        for command in (
            "git status --short",
            "git log --oneline -5",
            "git diff | git hash-object --stdin",
            "git -C ../copy apply --cached 1.patch",
            "git log --grep=commit 2>&1 | head",
            "grep -rn 'git push' docs",
            "grep -rn git docs",
            "git config --get user.name",
            "git config user.email",
            "gh api -X GET search/issues -f q=repo:o/r",
            "x=$((1<<3)); echo $x",
            "gh api repos/o/r/commits/abc/check-runs",
            "echo done",
        ):
            with self.subTest(command=command):
                self.assertTrue(self.repo.allowed(command, remote=False))

    def test_an_alias_does_not_hide_a_commit(self):
        git(self.repo.path, "config", "alias.ci", "commit")
        self.assertFalse(self.repo.allowed("git ci -m x", remote=False))
        self.assertFalse(self.repo.allowed("git -c alias.ci=commit ci -m x", remote=False))
        self.assertFalse(self.repo.allowed("C=commit; git $C -m x", remote=False))


class CloudSessionTest(unittest.TestCase):
    def setUp(self):
        self.repo = Repo(self, "claude/work")

    def test_a_cloud_session_commits_and_pushes_its_own_branch(self):
        for command in (
            "git add -A && git commit -s -F msg.txt",
            "git push -u origin claude/work",
            "git push origin HEAD:claude/work",
            "git push origin claude/work:refs/heads/claude/work",
            "GIT_TRACE=1 git -C . push -u origin claude/work",
            "git push -u origin claude/work 2>&1",
            "git push -u origin claude/work 2>&1 | tail -5",
            "git push -u origin claude/work > push.log",
            "git push -u origin claude/work # done",
            "timeout 60 git push -u origin claude/work",
            "git commit -F - <<'EOF'\nfix: it's done, git push origin main later\nEOF",
            "git checkout -b claude/next",
            "git checkout -b claude/next origin/main",
            "git switch -c claude/next",
            "git checkout claude/work",
            "gh api -X POST repos/o/r/pulls -f title=x -f head=claude/work -f base=main",
            "gh api repos/o/r/issues/3/assignees -f 'assignees[]=me'",
            "gh api -X PATCH repos/o/r/pulls/3 -f body=x",
            'gh api --method POST -H "Accept: application/vnd.github+json" -H "X-GitHub-Api-Version: 2022-11-28" '
            "/repos/o/r/pulls -f title=x -f head=claude/work -f base=main",
            "gh api -q .html_url -X POST repos/o/r/pulls -f title=x",
            'git commit -F - <<< "fix: x"',
        ):
            with self.subTest(command=command):
                self.assertTrue(self.repo.allowed(command))

    def test_a_cloud_session_never_reaches_another_branch(self):
        for command in (
            "git push",
            "git push origin HEAD",
            "git push origin main",
            "git push origin HEAD:main",
            "git push origin claude/work:main",
            "git push origin HEAD:claude/../main",
            "git push origin +claude/work",
            "git push origin +claude/work:claude/work",
            "git push --force origin claude/work",
            "git push -uf origin claude/work",
            "git push --force-with-lease origin claude/work",
            "git push --force-w origin claude/work",
            "git push origin :claude/work",
            "git push --delete origin claude/work",
            "git push --del origin claude/work",
            "git push --all origin",
            "git push --al origin",
            "git push --mirror origin",
            "git push --mirr origin",
            "git push --tags",
            "git push --tag origin claude/work",
            "git checkout main",
            "git checkout -b feature",
            "git checkout -b claude/..x",
            "git checkout -- src/lib.rs",
            "git checkout claude/work -- src/lib.rs",
            "git checkout --detach FETCH_HEAD",
            "git switch main",
        ):
            with self.subTest(command=command):
                self.assertFalse(self.repo.allowed(command))

    def test_creating_a_branch_never_discards_the_work_tree(self):
        for command in (
            "git checkout -f -b claude/x",
            "git checkout -b claude/x -f",
            "git switch --discard-changes -c claude/x",
            "git checkout -b claude/x --force",
        ):
            with self.subTest(command=command):
                self.assertFalse(self.repo.allowed(command))

    def test_configuration_cannot_redirect_a_push(self):
        for command in (
            "git -c push.default=matching push origin claude/work",
            "git -c remote.origin.push=refs/heads/main:refs/heads/main push origin claude/work",
            "git -c alias.p=push p origin main",
            "git config remote.origin.push refs/heads/main",
            "git send-pack origin main",
            "git subtree push --prefix=x origin main",
            "git submodule foreach git push origin main",
            "git --config-env=alias.p=X p origin main",
        ):
            with self.subTest(command=command):
                self.assertFalse(self.repo.allowed(command))

    def test_the_session_never_merges_its_pull_request(self):
        for command in (
            "gh pr merge 1 --squash",
            "gh api -X PUT repos/o/r/pulls/1/merge",
            "gh api -X PUT repos/o/r/pulls/1/ccr/auto_merge -f merge_method=squash",
            "gh api -X PATCH repos/o/r/git/refs/heads/main -f sha=abc",
            "gh api repos/o/r/git/refs -f ref=refs/heads/main -f sha=abc",
            "gh release create v1",
            "gh repo edit --default-branch claude/work",
            "bash -c 'gh pr merge 1'",
            "gh api -XPUT repos/o/r/pulls/1/merge",
            "gh api repos/o/r/git/refs -fref=refs/heads/main -fsha=abc",
            "gh api repos/o/r/git/refs --field=ref=refs/heads/main",
            "gh api -iXPUT repos/o/r/pulls/1/merge",
            "gh api -ifbase=main repos/o/r/pulls/1",
            "gh api -p repos/o/r/pulls repos/o/r/merges -f base=main -f head=claude/work",
            "gh api -q repos/o/r/pulls repos/o/r/merges -f base=main -f head=claude/work",
            "gh api --template x repos/o/r/merges -f base=main",
            "gh -R o/r pr merge 1",
            "gh --repo o/r pr merge 1",
            "gh ext install x/y",
            "gh extensions install x/y",
            "setsid gh api -X PUT repos/o/r/pulls/1/merge",
            "gh alias set m 'pr merge'",
        ):
            with self.subTest(command=command):
                self.assertFalse(self.repo.allowed(command))

    def test_the_branch_is_read_in_the_repository_the_command_targets(self):
        other = Repo(self, "main")
        self.assertFalse(self.repo.allowed(f"git -C {other.path} commit -m x"))
        self.assertFalse(self.repo.allowed(f"git --git-dir={other.path}/.git commit -m x"))

    def test_a_cloud_session_does_not_commit_on_main(self):
        main = Repo(self, "main")
        self.assertFalse(main.allowed("git commit -m x"))
        self.assertFalse(main.allowed("git add -A"))


class AlwaysRefusedTest(unittest.TestCase):
    def test_history_rewrites_are_refused_everywhere(self):
        repo = Repo(self, "claude/work")
        for command in (
            "git reset --hard",
            "git rebase main",
            "git merge FETCH_HEAD",
            "git tag v1",
            "git update-ref refs/heads/main HEAD",
            "git stash",
            "git worktree add ../x main",
        ):
            for remote in (False, True):
                with self.subTest(command=command, remote=remote):
                    self.assertFalse(repo.allowed(command, remote=remote))


class ShellReadingTest(unittest.TestCase):
    def setUp(self):
        self.repo = Repo(self, "main")

    def test_git_hidden_in_a_compound_line_is_found(self):
        for command in (
            "cargo test && git push origin main",
            "true; git commit -m x",
            "echo x | git commit -F -",
            "(cd .. && git push origin main)",
            "echo $(git push origin main)",
            'echo "$(git push origin main)"',
            'X="$(git commit -m x)"',
            "echo `git push origin main`",
            "bash -c 'git push origin main'",
            'sh -c "cd x && git commit -m y"',
            "env -i git push origin main",
            "env -u FOO git push origin main",
            "nice -n 5 git push origin main",
            "timeout 60 git push origin main",
            "stdbuf -oL git push origin main",
            "if true; then git push origin main; fi",
            "for b in x; do git push origin main; done",
            "{ git push origin main; }",
            "! git push origin main",
            "xargs -0 git rm",
            "/usr/bin/git push origin main",
            "git -c user.name=x commit -m y",
            "git --no-pager -C sub push origin main",
            "true\ngit push origin main",
            "git status # x\ngit push origin main",
            'echo "`git push origin main`"',
            "# see <<EOF\ngit commit -m x",
            "echo '<<EOF'\ngit commit -m x",
            "x=$((1<<EOF))\ngit commit -m x",
            "cat <<EOF\nbody\nEOF)\ngit commit -m x",
            "echo $(( $(git push origin main) ))",
            "echo `true`#; git push origin main",
            "echo $((1))#; git push origin main",
            "echo \\ #; git push origin main",
            "cat <<E\"OF\"\nx\nEOF\ngit push origin main",
            "cat <<EOF\nEOF)\ngit push origin main\nEOF",
            "cat <<<EOF\ngit commit -m x\nEOF",
            "echo a\\\n#; git push origin main",
        ):
            for remote in (False, True):
                with self.subTest(command=command, remote=remote):
                    self.assertFalse(self.repo.allowed(command, remote=remote))

    def test_an_unreadable_line_naming_git_is_refused(self):
        self.assertFalse(self.repo.allowed("git commit -m 'unclosed"))
        self.assertTrue(self.repo.allowed("echo 'unclosed"))

    def test_an_unreadable_inner_script_naming_git_is_refused(self):
        for command in (
            "bash -c \"# it's the last step\ngit commit -m y\"",
            "eval \"echo $'a\\'b'; git push origin main\"",
        ):
            for remote in (False, True):
                with self.subTest(command=command, remote=remote):
                    self.assertFalse(self.repo.allowed(command, remote=remote))


class HookProcessTest(unittest.TestCase):
    def run_hook(self, payload, remote, command=None, env=None):
        env = dict(env if env is not None else os.environ)
        env.pop("CLAUDE_CODE_REMOTE", None)
        if remote:
            env["CLAUDE_CODE_REMOTE"] = "true"
        return subprocess.run(
            command or [sys.executable, str(HOOK)], input=payload, capture_output=True, text=True, env=env
        )

    def test_the_hook_blocks_with_exit_code_2(self):
        repo = Repo(self, "claude/work")
        payload = json.dumps({"tool_input": {"command": "git commit -m x"}, "cwd": repo.path})
        local = self.run_hook(payload, remote=False)
        self.assertEqual(local.returncode, 2)
        self.assertIn("garde Git", local.stderr)
        self.assertEqual(self.run_hook(payload, remote=True).returncode, 0)

    def test_git_dir_with_a_commit_is_refused_in_the_cloud(self):
        repo = Repo(self, "claude/work")
        payload = json.dumps({"tool_input": {"command": "GIT_DIR=../x/.git git commit -m x"}, "cwd": repo.path})
        self.assertEqual(self.run_hook(payload, remote=True).returncode, 2)

    def test_a_crash_of_the_hook_blocks(self):
        for payload in ("not json", "[]", "null", '{"tool_input": "x"}', '{"tool_input": {"command": ["git"]}}'):
            with self.subTest(payload=payload):
                self.assertEqual(self.run_hook(payload, remote=True).returncode, 2)

    @unittest.skipIf(shutil.which("bash") is None, "the hook command runs in bash")
    def test_the_configured_command_blocks_without_python(self):
        settings = json.loads((ROOT / ".claude" / "settings.json").read_text(encoding="utf-8"))
        hooks = [
            h["command"]
            for entry in settings["hooks"]["PreToolUse"]
            if entry["matcher"] == "Bash"
            for h in entry["hooks"]
        ]
        self.assertEqual(len(hooks), 1)
        with tempfile.TemporaryDirectory() as empty:
            env = {"PATH": empty, "CLAUDE_PROJECT_DIR": str(ROOT)}
            payload = json.dumps({"tool_input": {"command": "git status"}})
            result = self.run_hook(payload, remote=False, command=[shutil.which("bash"), "-c", hooks[0]], env=env)
        self.assertEqual(result.returncode, 2)


if __name__ == "__main__":
    unittest.main()
