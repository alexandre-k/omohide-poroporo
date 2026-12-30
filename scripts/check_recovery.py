#!/usr/bin/env python3
"""Checks that the album's photos, videos and database copies open without the album.

It uses what is left when the server is gone: files downloaded from Google Drive, your key, and
the `age` tool (https://age-encryption.org). None of the album's own code is involved.

    python3 check_recovery.py ~/Downloads/おもひでぽろぽろ

It asks for your key, so take it from your password manager: that shows that the copy there is
the right one. `--key FILE` reads it from a file instead.

A part of the album folder is enough. アプリ用データ has to be in it, because the album's keys are
there and in the database copy the fingerprints of the originals.

It only reads. What it opens stays in memory and is never written to a disk, and it never shows a
key. It needs Python 3.11 or newer. The exit status is 0 when all is well, 1 when something is
wrong, and 2 when it could not check.
"""

import argparse
import datetime
import getpass
import hashlib
import re
import shutil
import sqlite3
import subprocess
import sys
import unicodedata
from pathlib import Path

KEY = re.compile(r"AGE-SECRET-KEY-(PQ-)?1[0-9A-Z]+")
BACKUP = re.compile(r"omohide-(\d{4}-\d{2}-\d{2})\b.*\.db(\.age)?$")
# "2026-12-29 2232 3f9a1c.jpg.age": the last part comes from the post and never changes.
PHOTO = re.compile(r"^\d{4}-\d{2}-\d{2} \d{4} ([0-9a-f]{6})\b")
BEGINNING = 16 * 1024
OLD_AFTER_DAYS = 2


class CannotCheck(Exception):
    pass


class OtherKey(Exception):
    pass


class Damaged(Exception):
    pass


def keys_in(text):
    """The keys in a key file, or several in one line, as in DRIVE_ENCRYPTION_KEY."""
    lines = (line for line in text.splitlines() if not line.lstrip().startswith("#"))
    words = " ".join(lines).split()
    if not words or not all(KEY.fullmatch(word) for word in words):
        # The text itself must not be shown.
        raise CannotCheck("That is not a key made by age-keygen (AGE-SECRET-KEY-1...).")
    return words


def public_part(key):
    """How age-keygen names it. Tells keys apart and opens nothing."""
    made = subprocess.run(["age-keygen", "-y"], input=f"{key}\n", capture_output=True, text=True)
    if made.returncode != 0:
        raise CannotCheck("A character in that key is wrong or missing. Copy it again.")
    return made.stdout.strip()


def opened(path, keys):
    """The content of a file as `age -d` gives it, part by part."""
    with subprocess.Popen(
        ["age", "--decrypt", "--identity", "-", str(path.absolute())],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as age:
        try:
            age.stdin.write("\n".join(keys).encode() + b"\n")
            age.stdin.close()
        except BrokenPipeError:
            pass
        while part := age.stdout.read(1024 * 1024):
            yield part
        problem = age.stderr.read().decode(errors="replace")
    if age.returncode != 0:
        # In its own words it could repeat a part of a key.
        raise OtherKey if "no identity matched" in problem else Damaged


def database_from(content):
    if content[18:20] == b"\x02\x02":
        # A file that was copied while it was in use. In memory there is no second file.
        content = content[:18] + b"\x01\x01" + content[20:]
    database = sqlite3.connect(":memory:")
    try:
        database.deserialize(content)
        problems = [row[0] for row in database.execute("PRAGMA integrity_check(3)")]
    except sqlite3.DatabaseError as e:
        raise Damaged from e
    if problems != ["ok"]:
        raise Damaged
    return database


class Originals:
    """What the database copy knows about the files. Finds a file by how it begins, because each
    begins with a key of its own."""

    def __init__(self, database):
        self.known = {}
        self.posted = set()
        has = {row[0] for row in database.execute("SELECT name FROM sqlite_master")}
        if "drive_encrypted_files" not in has:
            return
        for header, md5, size, post in database.execute(
            "SELECT e.header, e.md5, e.size_bytes, m.id FROM drive_encrypted_files e"
            " LEFT JOIN moments m ON m.object_key = e.drive_id"
        ):
            self.known[bytes(header)] = (md5, size, post)
            if post:
                self.posted.add(bytes(header))
        self.lengths = {len(header) for header in self.known}

    def find(self, beginning):
        for length in self.lengths if self.known else ():
            if beginning[:length] in self.known:
                return beginning[:length]
        return None


class Report:
    def __init__(self):
        self.bad = False

    def say(self, mark, text):
        clear_line()
        print(f"{mark:<4}{text}", flush=True)

    def ok(self, text):
        self.say("OK", text)

    def note(self, text):
        self.say("-", text)

    def no(self, text):
        self.bad = True
        self.say("NO", text)


def progress(text):
    if sys.stderr.isatty():
        print(f"\r\033[K{text}", end="", file=sys.stderr, flush=True)


def clear_line():
    progress("")


def count(number, what):
    return f"{number:,} {what}{'' if number == 1 else 's'}"


def files_in(paths):
    found = []
    for path in paths:
        if not path.exists():
            raise CannotCheck(f"There is no {path}")
        inside = sorted(path.rglob("*")) if path.is_dir() else [path]
        found += [f for f in inside if f.is_file() and not f.name.startswith(".")]
    return list(dict.fromkeys(found))


def name_of(path):
    # macOS stores Japanese names in another form.
    return unicodedata.normalize("NFC", path.name)


def check_keys(key_files, encrypted, owner, report):
    """All keys that open the files. None when the owner's opens nothing."""
    if not key_files:
        if encrypted:
            report.no(
                "Key: album-keys.age is not in these folders. Download アプリ用データ as well;"
                " without that file nothing opens."
            )
            return []
        report.note("Key: there is nothing encrypted here, so there is no key to check.")
        return owner
    keys = []
    for path in key_files:
        try:
            keys += keys_in(b"".join(opened(path, owner)).decode())
        except OtherKey:
            report.no(f"Key: your key is not the one that opens {path.name}. Try another copy of it.")
        except (Damaged, UnicodeDecodeError, CannotCheck):
            report.no(f"Key: {path.name} is damaged. Download it again.")
        else:
            report.ok(f"Key: your key opens the album's keys ({path.name}).")
    # Files from before the album had keys of its own open with the owner's.
    return list(dict.fromkeys(keys + owner)) if keys else []


def check_backup(backups, keys, report):
    """The newest copy of the database, opened, or None."""
    if not backups:
        report.no(
            "Backup: there is no database copy in these folders. Download アプリ用データ as well."
            " Without it the photos can be opened, but not compared with the originals."
        )
        return None
    day, path = max(backups, key=lambda b: (b[0], b[1].suffix == ".age"))
    try:
        content = path.read_bytes() if path.suffix != ".age" else b"".join(opened(path, keys))
        database = database_from(content)
        posts, owners = (
            database.execute(sql).fetchone()[0]
            for sql in (
                "SELECT COUNT(*) FROM moments",
                "SELECT COUNT(*) FROM members WHERE role = 'owner'",
            )
        )
    except OtherKey:
        report.no(f"Backup: {path.name} does not open with these keys.")
        return None
    except (Damaged, sqlite3.DatabaseError):
        report.no(f"Backup: {path.name} is damaged. Download it again, or try an older one.")
        return None
    age = (datetime.date.today() - day).days
    if not owners:
        report.no(f"Backup: {path.name} opens, but the family is not in it.")
    elif age > OLD_AFTER_DAYS:
        report.no(
            f"Backup: {path.name} is good and has {count(posts, 'post')}, but it is {age} days"
            " old. If Drive has no newer one, the nightly copy does not work."
        )
    else:
        report.ok(f"Backup: {path.name} is whole and has the family and {count(posts, 'post')}.")
    return database


def check_files(encrypted, keys, database, report):
    originals = Originals(database) if database else None
    same = unknown = 0
    seen = set()
    for i, path in enumerate(encrypted, 1):
        progress(f"{i} of {len(encrypted)}: {path.name}")
        md5, size = hashlib.md5(usedforsecurity=False), 0
        try:
            for part in opened(path, keys):
                md5.update(part)
                size += len(part)
        except OtherKey:
            report.no(f"{path}: opens with none of the keys.")
            continue
        except Damaged:
            report.no(f"{path}: is damaged or cut short.")
            continue
        with path.open("rb") as file:
            header = originals and originals.find(file.read(BEGINNING))
        if header is None:
            unknown += 1
            continue
        seen.add(header)
        known_md5, known_size, post = originals.known[header]
        named = PHOTO.match(name_of(path))
        if named and post and not post.removeprefix("m-").startswith(named[1]):
            report.no(f"{path}: opens, but another photo is in it than its name says.")
        elif known_size not in (None, size) or known_md5 not in (None, md5.hexdigest()):
            report.no(f"{path}: opens, but differs from the original.")
        elif known_md5 is None:
            unknown += 1
        else:
            same += 1
    if not encrypted:
        report.note("Photos and videos: none of the files here is encrypted.")
    if same:
        report.ok(f"Photos and videos: {count(same, 'file')} opened, each the same as the original.")
    if unknown:
        report.note(
            f"{count(unknown, 'file')} opened to the end, but nothing is known of the original to"
            " compare with, for example because it was added after the database copy was made."
        )
    if originals and (missing := len(originals.posted - seen)):
        report.note(
            f"{missing:,} of the {len(originals.posted):,} encrypted photos and videos in the"
            " database copy are not in these folders, so nothing is said about them."
        )


def main():
    parser = argparse.ArgumentParser(
        description=__doc__.split("\n\n")[0],
        epilog="Needs the `age` tool. See docs/encryption.md.",
    )
    parser.add_argument("paths", nargs="+", type=Path, help="downloaded folders or files")
    parser.add_argument("--key", type=Path, help="a file with your key; without it you are asked")
    args = parser.parse_args()
    report = Report()
    try:
        if sys.version_info < (3, 11):
            raise CannotCheck("This needs Python 3.11 or newer.")
        if not (shutil.which("age") and shutil.which("age-keygen")):
            raise CannotCheck("The age tool is not installed: https://age-encryption.org")
        files = files_in(args.paths)
        named = [(BACKUP.search(name_of(f)), f) for f in files]
        backups = [(datetime.date.fromisoformat(m[1]), f) for m, f in named if m]
        others = [f for m, f in named if not m]
        key_files = [f for f in others if re.match(r"album-keys\b.*\.age$", f.name)]
        encrypted = [f for f in others if f.suffix == ".age" and f not in key_files]
        plain = len(others) - len(key_files) - len(encrypted)

        text = args.key.read_text() if args.key else getpass.getpass("Your key (not shown): ")
        owner = keys_in(text)
        # A new kind of key has a public part of 1,900 characters. The album shows as much of it.
        report.note(f"Your key is {', '.join(public_part(key)[:62] for key in owner)}")
        keys = check_keys(key_files, encrypted or backups, owner, report)
        # Without the right key the same would be said again for every file.
        if keys:
            check_files(encrypted, keys, check_backup(backups, keys, report), report)
        if plain:
            report.note(f"{count(plain, 'file')} not encrypted and not looked at.")
    except (CannotCheck, OSError) as e:
        clear_line()
        print(f"Could not check: {e}", file=sys.stderr)
        return 2
    print()
    print("Something is wrong, see NO above." if report.bad else "All that was checked is good.")
    return int(report.bad)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        clear_line()
        sys.exit(2)
