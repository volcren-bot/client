import json
import re
import sys
from pathlib import Path

from banked_experience import lua, number, split, without_comments

ROW = re.compile(r'(\w+)\s*\(((?:"[^"]*"|[^()"])*)\)\s*(\{.*\})?', re.S)
NAME = re.compile(r'getName\(.*?return ("[^"]*");', re.S)


def rows(path, enum):
    text = without_comments(path.read_text())
    body = text[text.index("{", text.index(f"enum {enum}")) + 1 :]
    end = re.search(r"^\t;", body, flags=re.M).start()
    for row in split(body[:end]):
        found = ROW.fullmatch(row)
        if not found:
            sys.exit(f"{enum}: can't read {row!r}")
        yield found[1], split(found[2]), found[3] or ""


def constants(path):
    values, name = {}, None
    for line in path.read_text().splitlines():
        if inner := re.search(r"static final class (\w+)", line):
            name = inner[1]
        elif found := re.search(r"static final int (\w+) = (\w+);", line):
            key = (name, found[1])
            values[key] = int(found[2]) if found[2].isdigit() else values[(name, found[2])]
    return values


def action(skill, key, given, body, items, sprites):
    made = {"key": key}
    numbers = []
    for part in given:
        if part.startswith("ItemID."):
            made["item"] = items[(None, part.removeprefix("ItemID."))]
        elif part.startswith("SpriteID."):
            made["sprite"] = sprites[tuple(part.removeprefix("SpriteID.").split("."))]
        elif part.startswith('"'):
            made["name"] = json.loads(part)
        elif "Method." in part:
            made["method"] = part.split(".")[1]
        elif part in ("true", "false"):
            if skill == "Runecraft" and "method" not in made:
                made["method"] = "TIARA" if part == "true" else "RUNE"
        else:
            numbers.append(number(re.sub(r"(?<=[\d.])f", "", part)))
    if named := NAME.search(body):
        made["name"] = json.loads(named[1])
    made["level"], made["xp"] = numbers
    if ("item" in made) == ("sprite" in made):
        sys.exit(f"{skill} {key}: needs one picture")
    order = ("key", "name", "item", "sprite", "level", "xp", "method")
    return {field: made[field] for field in order if field in made}


def main(folder, gameval, out):
    items = constants(gameval / "ItemID.java")
    sprites = constants(gameval / "SpriteID.java")
    goals = constants(gameval / "VarPlayerID.java")
    lines = ['--!strict\nlocal Types = require("../types")\n', "local skills: { Types.Skill } = {"]
    total = 0
    types = (folder / "CalculatorType.java").read_text()
    for key in re.findall(r"^\t(\w+)\(Skill\.", types, flags=re.M):
        skill = key.capitalize()
        picture = sprites.get(("Staticons", key)) or sprites[("Staticons2", key)]
        goal = goals[(None, f"XPDROPS_{key}_END")]
        head = lua({"name": skill, "sprite": picture, "goal": goal})[:-2]
        lines.append(f"\t{head}, actions = {{")
        for row in rows(folder / "skills" / f"{skill}Action.java", f"{skill}Action"):
            lines.append(f"\t\t{lua(action(skill, *row, items, sprites))},")
            total += 1
        lines.append("\t} },")
    lines.append("}\n\nreturn skills")
    out.write_text("\n".join(lines) + "\n")
    print(f"{total} actions")


main(*map(Path, sys.argv[1:]))
