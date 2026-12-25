import json
import re
import sys
from pathlib import Path

def without_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def split(text):
    parts, depth, quoted, start = [], 0, False, 0
    for at, letter in enumerate(text):
        if letter == '"':
            quoted = not quoted
        elif quoted:
            continue
        elif letter in "({":
            depth += 1
        elif letter in ")}":
            depth -= 1
        elif letter == "," and depth == 0:
            parts.append(text[start:at].strip())
            start = at + 1
    parts.append(text[start:].strip())
    return [part for part in parts if part]


def constants(path, enum):
    text = without_comments(path.read_text())
    body = text[text.index("{", text.index(f"enum {enum}")) + 1 :]
    end = re.search(r"^\t;", body, flags=re.M).start()
    rows = []
    for row in split(body[:end]):
        found = re.fullmatch(r"(\w+)\s*\((.*)\)", row, flags=re.S)
        if not found:
            sys.exit(f"{enum}: can't read {row!r}")
        rows.append((found[1], split(found[2])))
    return rows


def number(text):
    if not re.fullmatch(r"[\d.]+(\s*[*/]\s*[\d.]+)*", text):
        sys.exit(f"not a number: {text!r}")
    first, *rest = re.split(r"\s*([*/])\s*", text)
    value = float(first)
    for sign, other in zip(rest[::2], rest[1::2]):
        value = value * float(other) if sign == "*" else value / float(other)
    return int(value) if value == int(value) else round(value, 6)


def lua(value):
    if isinstance(value, dict):
        fields = [f"{key} = {lua(field)}" for key, field in value.items() if field is not None]
        return "{ " + ", ".join(fields) + " }"
    if isinstance(value, list):
        return "{ " + ", ".join(map(lua, value)) + " }"
    return json.dumps(value)


def main(folder, item_ids, out):
    own, noted, *_ = item_ids.read_text().split("public static final class")
    ids = dict(re.findall(r"int (\w+) = (\d+);", own))
    notes = dict(re.findall(r"int (\w+) = (\d+);", noted))
    used = set()

    def item_id(text):
        name = text.removeprefix("ItemID.")
        used.add(name)
        return int(ids[name])

    def stack(text):
        parts = split(re.fullmatch(r"new ItemStack\((.*)\)", text)[1])
        return {"id": item_id(parts[0]), "count": number(parts[1])}

    secondaries = {}
    for name, given in constants(folder / "Secondaries.java", "Secondaries"):
        special = re.fullmatch(r"new (ByDose|Crushable|Degrime)\((.*)\)", given[0])
        if not special:
            secondaries[name] = {"stacks": [stack(part) for part in given]}
        elif special[1] == "Degrime":
            secondaries[name] = {"degrime": item_id("ItemID.NATURERUNE")}
        else:
            key = "doses" if special[1] == "ByDose" else "crushed"
            secondaries[name] = {key: [item_id(part) for part in split(special[2])]}

    items = {}
    for name, given in constants(folder / "ExperienceItem.java", "ExperienceItem"):
        by_dose = given[0].startswith("Skill.")
        skill = given[0] if by_dose else given[1]
        chosen = given[2:] if by_dose else given[:1]
        items[name] = {
            "key": name,
            "skill": skill.removeprefix("Skill.").capitalize(),
            "ids": [item_id(part) for part in chosen],
            "by_dose": True if by_dose and given[1] == "true" else None,
            "activities": [],
        }

    for name, given in constants(folder / "Activity.java", "Activity"):
        random = given.pop(4) if given[4] in ("true", "false") else "false"
        icon, label, level, xp, item, needs, output = given
        items[item.removeprefix("ExperienceItem.")]["activities"].append(
            {
                "key": name,
                "name": json.loads(label),
                "level": number(level),
                "xp": number(xp),
                "random": True if random == "true" else None,
                "needs": None if needs == "null" else needs.removeprefix("Secondaries."),
                "output": None if output == "null" else stack(output),
            }
        )

    lines = ["--!strict\nlocal Types = require(\"../types\")\n"]
    lines.append("local needs: { [string]: Types.Needs } = {")
    lines += [f"\t{name} = {lua(needs)}," for name, needs in secondaries.items()]
    lines.append("}\n\nlocal items: { Types.Item } = {")
    for item in items.values():
        if not item["activities"]:
            print(f"left out, no activity: {item['key']}")
            continue
        activities = item.pop("activities")
        head = lua(item)[:-2]
        lines.append(f"\t{head}, activities = {{")
        lines += [f"\t\t{lua(activity)}," for activity in activities]
        lines.append("\t} },")
    lines.append("}\n\nlocal notes: { [number]: number } = {")
    lines += [f"\t[{notes[name]}] = {ids[name]}," for name in sorted(used) if name in notes]
    lines.append("}\n\nreturn { items = items, needs = needs, notes = notes }")
    out.write_text("\n".join(lines) + "\n")
    print(f"{len(items)} items")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
