"""Supply generated files to standalone Lua tests without inline shell scripts."""
import sys

from civ6_control.rivals import files, levers


def main(kind: str) -> None:
    if kind == "rivals":
        payload = files()
    elif kind == "levers":
        payload = levers.files("test")
    else:
        raise ValueError("unknown mod test build")
    out = sys.stdout.buffer
    for name, text in payload.items():
        data = text.encode("utf-8")
        out.write(f"{len(data)} {name}\n".encode("utf-8"))
        out.write(data)
    out.write(b"done\n")


if __name__ == "__main__":
    main(sys.argv[1])
