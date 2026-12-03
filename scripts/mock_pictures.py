"""Copies a few pictures of your own Kabegami collection into ui/dev-public/mock/, so the
interface in a browser (`npm run dev`, then http://localhost:1420/?mock) shows real wallpapers.

The folder is ignored by git and only served by the dev server: nothing of it is committed or
bundled. Without it, the mocks draw plain gradients.

    python scripts/mock_pictures.py [--count 60]
"""

import argparse
import json
import os
import sqlite3
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "ui" / "dev-public" / "mock"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--count", type=int, default=60)
    args = parser.parse_args()

    data = Path(os.environ["APPDATA"]) / "Kabegami"
    settings = json.loads((data / "settings.json").read_text(encoding="utf-8"))
    images_dir = Path(settings.get("images_dir") or Path.home() / "Pictures" / "Kabegami")
    db = sqlite3.connect(f"file:{data / 'library.db'}?mode=ro", uri=True)
    rows = db.execute(
        "SELECT id, work, filename, width, height, favourite, added_at, swatch FROM images"
        " WHERE swatch IS NOT NULL ORDER BY added_at DESC LIMIT ?",
        (args.count,),
    ).fetchall()

    OUT.mkdir(parents=True, exist_ok=True)
    pictures = []
    for id_, work, filename, width, height, favourite, added_at, swatch in rows:
        source = images_dir / filename
        if not source.is_file():
            continue
        with Image.open(source) as im:
            im = im.convert("RGB")
            im.thumbnail((1280, 1280))
            im.save(OUT / f"{id_}.jpg", quality=82)
        pictures.append(
            {
                "id": id_,
                "work": work,
                "width": width,
                "height": height,
                "favourite": bool(favourite),
                "addedAt": added_at,
                "swatch": json.loads(swatch),
            }
        )
    (OUT / "pictures.json").write_text(json.dumps(pictures, ensure_ascii=False), encoding="utf-8")
    print(f"{len(pictures)} pictures in {OUT}")


if __name__ == "__main__":
    main()
