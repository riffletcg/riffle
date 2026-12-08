"""Nothing under src/ names the author's machine or account.

Nothing public points at the repository's first address, and the README's shell blocks
run in any POSIX shell, on a Mac or on Linux.
"""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "src"
README = ROOT / "README.md"
# the author's folders and account, in any case
NAMES = ("atelier", "keltz")
# one machine's home folders
HOMES = ("/Users/", "/home/")
# The repository's first address. It moved to riffletcg/riffle, but every id is uuid5 of
# this address, so the id namespace names it forever. Only the files listed may name it.
FIRST_HOME = "github.com/keltzbm/riffle"
FIRST_HOME_FILES = {
    # the id namespace
    "src/riffle/db/ids.py",
    "src/riffle/build/identity.py",
}
# what anyone reads on GitHub, besides the source
PUBLIC = ("README.md", "CONTRIBUTING.md", "SECURITY.md", "docs", ".github")
FENCE = re.compile(r"^```(\w*)[^\n]*\n(.*?)^```", re.MULTILINE | re.DOTALL)
SHELLS = {"bash", "sh", "shell", "zsh", "console"}
ZSH_ONLY = re.compile(r"\b(?:print -r|setopt)\b")
# a crontab line, five fields or an @daily, with riffle sync as its command
CRON_LINE = re.compile(
    r"^\s*(?:@\w+|(?:[\d*,/-]+\s+){5}).*\briffle sync\b", re.MULTILINE
)


def files(path: Path) -> list[Path]:
    """The file at path, or every file in the folder at path, except compiled Python."""
    found = (
        [path] if path.is_file() else sorted(p for p in path.rglob("*") if p.is_file())
    )
    return [p for p in found if "__pycache__" not in p.parts]


def own_names(root: Path) -> list[str]:
    """Return each line under root that names the author's folders, account, or machine.

    Each is given as path:line: text; the repository's first address doesn't count.
    """
    found = []
    for path in files(root):
        for n, line in enumerate(
            path.read_text(encoding="utf-8", errors="replace").splitlines(), 1
        ):
            bare = line.replace(FIRST_HOME, "")
            if any(name in bare.lower() for name in NAMES) or any(
                home in bare for home in HOMES
            ):
                found.append(f"{path.relative_to(root)}:{n}: {line.strip()}")
    return found


def first_home_lines(root: Path, names: tuple[str, ...]) -> list[str]:
    """Return each line naming the repository's first address.

    Only the files or folders named under root are read.

    Lines in the files that must keep it are left out; each is given as path:line: text.
    """
    found = []
    for name in names:
        for path in files(root / name):
            relative = path.relative_to(root).as_posix()
            if relative not in FIRST_HOME_FILES:
                for n, line in enumerate(
                    path.read_text(encoding="utf-8", errors="replace").splitlines(), 1
                ):
                    if FIRST_HOME in line:
                        found.append(f"{relative}:{n}: {line.strip()}")
    return found


def shell_blocks(text: str) -> list[str]:
    """The bodies of the shell code blocks in a Markdown text."""
    return [body for lang, body in FENCE.findall(text) if lang in SHELLS]


def zsh_builtins(text: str) -> list[str]:
    """Return each line of a shell code block that only zsh runs.

    bash says `print: command not found`, and `sh -n` passes both, so a parse check
    can't catch them.
    """
    return [
        line
        for body in shell_blocks(text)
        for line in body.splitlines()
        if ZSH_ONLY.search(line)
    ]


def test_the_source_names_no_one_s_machine():
    assert own_names(SRC) == []


def test_the_check_finds_a_planted_name_and_passes_the_project_url(tmp_path):
    (tmp_path / "a.py").write_text('VAULT = "~/atelier/library"\n', encoding="utf-8")
    (tmp_path / "b.py").write_text(f'URL = "https://{FIRST_HOME}"\n', encoding="utf-8")
    (tmp_path / "c.py").write_text(
        'LABEL = "com.keltzbm.riffle"\nHOME = "/home/pat"\n', encoding="utf-8"
    )
    assert own_names(tmp_path) == [
        'a.py:1: VAULT = "~/atelier/library"',
        'c.py:1: LABEL = "com.keltzbm.riffle"',
        'c.py:2: HOME = "/home/pat"',
    ]


def test_only_the_id_namespace_names_the_first_address():
    assert first_home_lines(ROOT, ("src", *PUBLIC)) == []


def test_the_check_finds_the_first_address_outside_the_files_that_keep_it(tmp_path):
    db = tmp_path / "src" / "riffle" / "db"
    db.mkdir(parents=True)
    (db / "ids.py").write_text(
        f'NAMESPACE = "https://{FIRST_HOME}"\n', encoding="utf-8"
    )
    (tmp_path / "README.md").write_text(
        f"Clone https://{FIRST_HOME}.git\n", encoding="utf-8"
    )
    found = first_home_lines(tmp_path, ("src", "README.md"))
    assert found == [f"README.md:1: Clone https://{FIRST_HOME}.git"]


def test_the_readme_s_shell_blocks_run_in_bash_too():
    assert zsh_builtins(README.read_text(encoding="utf-8")) == []


def test_the_check_finds_a_planted_zsh_builtin():
    planted = (
        "Set the password:\n\n```zsh\npw=$(openssl rand -hex 24)\n"
        'print -r -- "POSTGRES_PASSWORD=$pw" > .env\n```\n\n'
        "`print -r` in prose is fine.\n\n```bash\nsetopt "
        "extended_glob\n```\n\n```python\nsetopt = 1\n```\n"
    )
    assert zsh_builtins(planted) == [
        'print -r -- "POSTGRES_PASSWORD=$pw" > .env',
        "setopt extended_glob",
    ]


def test_the_readme_schedules_linux_with_systemd_not_cron():
    text = README.read_text(encoding="utf-8")
    assert not CRON_LINE.search(text), (
        "a cron line for riffle sync, where riffle schedule writes a timer"
    )
    assert "systemd" in text


CONTRIBUTING = ROOT / "CONTRIBUTING.md"
INSTALL_ORDER = [
    "uv sync",
    "chmod 600 ~/.pgpass",
    "riffle db up",
    "riffle init --vault",
    "riffle sync",
]


def test_the_readme_s_install_path_runs_top_to_bottom_on_a_fresh_machine():
    blocks = "\n".join(shell_blocks(README.read_text(encoding="utf-8")))
    places = [blocks.find(step) for step in INSTALL_ORDER]
    assert -1 not in places, dict(zip(INSTALL_ORDER, places, strict=True))
    assert places == sorted(places), "the install steps aren't in order"
    assert re.search(r"^printf .*POSTGRES_PASSWORD", blocks, re.MULTILINE), (
        "the password isn't written with printf"
    )


def test_tab_completion_makes_its_folder_and_installs_for_the_user_s_shell():
    blocks = "\n".join(shell_blocks(README.read_text(encoding="utf-8")))
    assert "mkdir -p ~/.local/bin" in blocks and "riffle --install-completion" in blocks


def test_contributing_s_setup_carries_the_env_step():
    blocks = "\n".join(shell_blocks(CONTRIBUTING.read_text(encoding="utf-8")))
    assert ".env" in blocks or "POSTGRES_PASSWORD" in blocks
