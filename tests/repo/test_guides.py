"""The README, the contributing guide, and docs/ work for anyone who clones Riffle."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GUIDES = ["README.md", "CONTRIBUTING.md"]
ADVISORIES = "https://github.com/riffletcg/riffle/security/advisories/new"


def test_the_guides_name_no_one_s_own_folders():
    for name in GUIDES:
        text = (ROOT / name).read_text(encoding="utf-8")
        assert "~/atelier" not in text and "/Users/" not in text, name


def test_the_guides_and_the_pages_in_docs_link_only_files_that_exist():
    pages = [ROOT / name for name in GUIDES] + sorted((ROOT / "docs").rglob("*.md"))
    missing = []
    for page in pages:
        text = page.read_text(encoding="utf-8")
        targets = re.findall(r'(?:\]\(|src=")(?!https?:|#|mailto:)([^)"#\s]+)', text)
        missing += [
            f"{page.relative_to(ROOT)}: {target}"
            for target in targets
            if not (page.parent / target).exists()
        ]
    assert missing == []


def test_issues_open_with_a_form_and_security_problems_go_privately():
    forms = ROOT / ".github" / "ISSUE_TEMPLATE"
    names = sorted(form.name for form in forms.glob("*.yml"))
    assert names == [
        "1-bug.yml",
        "2-wrong-data.yml",
        "3-idea.yml",
        "4-source-change.yml",
        "config.yml",
    ]
    config = (forms / "config.yml").read_text(encoding="utf-8")
    assert "blank_issues_enabled: false" in config
    assert ADVISORIES in config
    assert ADVISORIES in (ROOT / "SECURITY.md").read_text(encoding="utf-8")


def test_every_path_has_an_owner_and_pull_requests_name_their_row_danger_and_checks():
    codeowners = (ROOT / ".github" / "CODEOWNERS").read_text(encoding="utf-8")
    assert re.search(r"^\* @\S+", codeowners, re.MULTILINE), "no owner for every path"
    template = (ROOT / ".github" / "pull_request_template.md").read_text(
        encoding="utf-8"
    )
    for heading in (
        "Roadmap row",
        "Merge danger",
        "Security and privacy",
        "Checks",
        "CHANGELOG",
    ):
        assert heading in template, heading
