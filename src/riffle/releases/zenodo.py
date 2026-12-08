"""Depositing a release at Zenodo through its REST API, and a stand-in for that API.

The sequence is Zenodo's documented one (https://developers.zenodo.org/): create a draft
(a new record, or a new version of the record before it), reserve the draft's DOI by
saving its metadata with ``prereserve_doi``, upload each file to the draft's bucket, and
publish. A draft that is never published is deleted, and with it its reserved DOI; a
published record cannot be deleted. ``Zenodo`` speaks to the real service or to its
sandbox, by the address it is given, with a token the owner supplies; nothing here holds
one.

``StandIn`` answers the same requests in process, as Zenodo does, refusing what Zenodo
refuses: a request without the token, an upload to a published record, a publish without
files or without the metadata a record needs, more than a hundred files, and the
deletion of a published record. It keeps its state in a folder, so one rehearsal can
span commands.
"""

import hashlib
import json
import re
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import httpx

from riffle.common import files
from riffle.common.errors import RiffleError

SANDBOX = "https://sandbox.zenodo.org/api"
"""Zenodo's sandbox, where a rehearsal deposits unless its settings name another."""
MOST_FILES = 100
TEST_PREFIX = "10.5072"
"""The DOI prefix of the sandbox and the stand-in: DOIs that resolve nowhere."""
NEEDED = ("upload_type", "title", "creators", "description")


class Failed(RiffleError):
    """Zenodo refused a request, or could not be reached."""


@dataclass(frozen=True)
class Draft:
    """A record not yet published, and the DOI reserved for it."""

    id: int
    doi: str


class Zenodo:
    """Zenodo's deposit API, at an address, with a token."""

    def __init__(
        self, base: str, token: str, transport: httpx.BaseTransport | None = None
    ) -> None:
        """Speak to the API at an address with a token, through a transport.

        The transport may be the stand-in.
        """
        self.base = base.rstrip("/")
        self._client = httpx.Client(
            headers={"Authorization": f"Bearer {token}"},
            transport=transport,
            timeout=120,
        )

    def _call(self, method: str, url: str, **given: Any) -> Any:
        try:
            answer = self._client.request(
                method, url if "://" in url else self.base + url, **given
            )
        except httpx.HTTPError as e:
            raise Failed(f"Zenodo could not be reached: {e}") from e
        if answer.is_error:
            raise Failed(
                f"Zenodo refused {method} {url}: {answer.status_code} "
                f"{answer.text[:300]}"
            )
        return answer.json() if answer.content else None

    def reserve(
        self, metadata: Mapping[str, Any], previous: int | None = None
    ) -> Draft:
        """Create a draft and reserve its DOI.

        The draft is a new version of a published record when one is named.
        """
        if previous is None:
            made = self._call("POST", "/deposit/depositions", json={})
        else:
            versioned = self._call(
                "POST", f"/deposit/depositions/{previous}/actions/newversion"
            )
            made = self._call("GET", versioned["links"]["latest_draft"])
            for held in self._call("GET", f"/deposit/depositions/{made['id']}/files"):
                self._call(
                    "DELETE", f"/deposit/depositions/{made['id']}/files/{held['id']}"
                )
        saved = self._call(
            "PUT",
            f"/deposit/depositions/{made['id']}",
            json={"metadata": {**metadata, "prereserve_doi": True}},
        )
        return Draft(saved["id"], saved["metadata"]["prereserve_doi"]["doi"])

    def uploaded(self, draft: int) -> dict[str, str]:
        """Return a draft's files, by name, with their MD5 as Zenodo gives it."""
        return {
            held["filename"]: held["checksum"]
            for held in self._call("GET", f"/deposit/depositions/{draft}/files")
        }

    def upload(self, draft: int, name: str, data: bytes) -> None:
        """Put one file in a draft's bucket."""
        bucket = self._call("GET", f"/deposit/depositions/{draft}")["links"]["bucket"]
        self._call(
            "PUT",
            f"{bucket}/{name}",
            content=data,
            headers={"Content-Type": "application/octet-stream"},
        )

    def publish(self, draft: int) -> str:
        """Publish a draft, and return its DOI."""
        return str(
            self._call("POST", f"/deposit/depositions/{draft}/actions/publish")["doi"]
        )

    def published(self, draft: int) -> bool | None:
        """Say whether a record is published; none when there is no such record."""
        try:
            held = self._call("GET", f"/deposit/depositions/{draft}")
        except Failed:
            return None
        return bool(held["submitted"])

    def discard(self, draft: int) -> None:
        """Delete a draft that was never published, and the DOI reserved for it."""
        self._call("DELETE", f"/deposit/depositions/{draft}")

    def download(self, record: int, name: str) -> bytes:
        """Return one file of a published record."""
        answer = self._client.get(f"{self.base}/records/{record}/files/{name}/content")
        if answer.is_error:
            raise Failed(
                f"Zenodo has no file {name} in record {record}: {answer.status_code}"
            )
        return answer.content


_ROUTE = re.compile(
    r"/api(?:/deposit/depositions(?:/(?P<id>\d+)(?:/(?P<what>files|actions)(?:/(?P<rest>[^/]+))?)?)?|/files/(?P<bucket>\d+)/(?P<name>[^/]+)|/records/(?P<record>\d+)/files/(?P<file>[^/]+)/content)"
)


class StandIn(httpx.BaseTransport):
    """Zenodo's deposit API, answered in process from a folder.

    Args:
        folder: Where the records and their files are kept.
        token: The token a request must carry.
        host: The address the stand-in answers at.
    """

    def __init__(
        self,
        folder: Path,
        token: str = "stand-in",  # noqa: S107
        host: str = "https://zenodo.stand-in",
    ) -> None:
        """Answer at a host, for requests carrying a token, from a folder."""
        self.folder = folder
        self.token = token
        self.base = f"{host}/api"
        folder.mkdir(parents=True, exist_ok=True)

    @property
    def _state(self) -> Path:
        return self.folder / "records.json"

    def records(self) -> dict[str, dict[str, Any]]:
        """Return every record the stand-in holds, by id."""
        held: dict[str, dict[str, Any]] = files.read_json(self._state, {})
        return held

    def _save(self, records: Mapping[str, Any]) -> None:
        files.write_json(self._state, records)

    def _view(self, record: Mapping[str, Any]) -> dict[str, Any]:
        number = record["id"]
        links = {
            "self": f"{self.base}/deposit/depositions/{number}",
            "bucket": f"{self.base}/files/{number}",
        }
        if record.get("draft_of_next"):
            links["latest_draft"] = (
                f"{self.base}/deposit/depositions/{record['draft_of_next']}"
            )
        metadata = dict(record["metadata"])
        if record.get("reserved"):
            metadata["prereserve_doi"] = {"doi": record["doi"], "recid": number}
        return {
            "id": number,
            "links": links,
            "metadata": metadata,
            "submitted": record["published"],
            "state": "done" if record["published"] else "unsubmitted",
            "doi": record["doi"] if record["published"] else "",
            "conceptrecid": record["concept"],
        }

    def handle_request(self, request: httpx.Request) -> httpx.Response:
        """Answer one request as Zenodo would, keeping what it changed."""
        if request.headers.get("Authorization") != f"Bearer {self.token}":
            return httpx.Response(
                401, json={"message": "the token is missing or wrong"}
            )
        route = _ROUTE.fullmatch(request.url.path)
        if route is None:
            return httpx.Response(404, json={"message": "no such address"})
        records = self.records()
        status, body = self._answer(request, route, records)
        self._save(records)
        if isinstance(body, bytes):
            return httpx.Response(status, content=body)
        return httpx.Response(status, json=body)

    def _new(self, records: dict[str, Any], concept: int | None) -> dict[str, Any]:
        # Zenodo never gives an id twice, a deleted draft's included.
        issued = self.folder / "issued"
        number = 1 + int(issued.read_text() if issued.exists() else 0)
        issued.write_text(str(number))
        record = {
            "id": number,
            "concept": concept or number,
            "doi": f"{TEST_PREFIX}/zenodo.{number}",
            "metadata": {},
            "files": {},
            "published": False,
            "reserved": False,
        }
        records[str(number)] = record
        return record

    def _answer(
        self, request: httpx.Request, route: re.Match[str], records: dict[str, Any]
    ) -> tuple[int, Any]:
        if route["bucket"]:
            return self._upload(
                records.get(route["bucket"]), route["name"], request.content
            )
        if route["record"]:
            record = records.get(route["record"])
            if (
                record is None
                or not record["published"]
                or route["file"] not in record["files"]
            ):
                return 404, {"message": "no such file"}
            return 200, (
                self.folder / "files" / route["record"] / route["file"]
            ).read_bytes()
        if route["id"] is None:
            if request.method != "POST":
                return 405, {"message": "only a new draft is made here"}
            return 201, self._view(self._new(records, None))
        record = records.get(route["id"])
        if record is None:
            return 404, {"message": "no such deposition"}
        if route["what"] == "files":
            return self._files(record, request.method, route["rest"])
        if route["what"] == "actions":
            return self._action(records, record, route["rest"])
        return self._deposition(request, records, record)

    def _deposition(
        self, request: httpx.Request, records: dict[str, Any], record: dict[str, Any]
    ) -> tuple[int, Any]:
        """Read, change, or delete one deposition."""
        if request.method == "GET":
            return 200, self._view(record)
        if request.method == "PUT":
            if record["published"]:
                return 400, {
                    "message": "a published record's metadata is changed only by "
                    "editing it"
                }
            metadata = dict(json.loads(request.content)["metadata"])
            record["reserved"] = record["reserved"] or bool(
                metadata.pop("prereserve_doi", False)
            )
            record["metadata"] = metadata
            return 200, self._view(record)
        if request.method == "DELETE":
            if record["published"]:
                return 403, {"message": "a published record cannot be deleted"}
            del records[str(record["id"])]
            self._settled(records, record)
            return 201, None
        return 405, {"message": "not allowed"}

    @staticmethod
    def _settled(records: dict[str, Any], record: Mapping[str, Any]) -> None:
        """Forget a draft as the next version of the record it was drafted from."""
        for held in records.values():
            if held.get("draft_of_next") == record["id"]:
                del held["draft_of_next"]

    def _upload(
        self, record: dict[str, Any] | None, name: str, data: bytes
    ) -> tuple[int, Any]:
        if record is None:
            return 404, {"message": "no such bucket"}
        if record["published"]:
            return 403, {"message": "a published record's files cannot change"}
        if name not in record["files"] and len(record["files"]) >= MOST_FILES:
            return 400, {"message": f"a record holds at most {MOST_FILES} files"}
        stored = self.folder / "files" / str(record["id"]) / name
        stored.parent.mkdir(parents=True, exist_ok=True)
        stored.write_bytes(data)
        record["files"][name] = {
            "checksum": hashlib.md5(data, usedforsecurity=False).hexdigest(),
            "size": len(data),
        }
        return 201, {"key": name, "size": len(data)}

    def _files(
        self, record: dict[str, Any], method: str, rest: str | None
    ) -> tuple[int, Any]:
        if method == "GET":
            listed = [
                {
                    "id": name,
                    "filename": name,
                    "checksum": held["checksum"],
                    "filesize": held["size"],
                }
                for name, held in sorted(record["files"].items())
            ]
            return 200, listed
        if method == "DELETE" and rest in record["files"] and not record["published"]:
            del record["files"][rest]
            return 204, None
        return 400, {"message": "that file cannot be removed"}

    def _action(
        self, records: dict[str, Any], record: dict[str, Any], action: str | None
    ) -> tuple[int, Any]:
        if action == "publish":
            return self._published(records, record)
        if action == "newversion":
            if not record["published"]:
                return 400, {"message": "only a published record takes a new version"}
            if not record.get("draft_of_next"):
                made = self._new(records, record["concept"])
                made["files"] = dict(record["files"])
                for name in made["files"]:
                    kept = self.folder / "files" / str(made["id"]) / name
                    kept.parent.mkdir(parents=True, exist_ok=True)
                    kept.write_bytes(
                        (self.folder / "files" / str(record["id"]) / name).read_bytes()
                    )
                made["metadata"] = dict(record["metadata"])
                record["draft_of_next"] = made["id"]
            return 201, self._view(record)
        return 404, {"message": "no such action"}

    def _published(
        self, records: dict[str, Any], record: dict[str, Any]
    ) -> tuple[int, Any]:
        """Publish a draft that has files and the metadata a record needs."""
        if record["published"]:
            return 400, {"message": "the record is already published"}
        if not record["files"]:
            return 400, {"message": "a record needs at least one file"}
        missing = [name for name in NEEDED if not record["metadata"].get(name)]
        if missing:
            return 400, {"message": f"the metadata lacks {', '.join(missing)}"}
        record["published"] = True
        self._settled(records, record)
        return 202, self._view(record)
